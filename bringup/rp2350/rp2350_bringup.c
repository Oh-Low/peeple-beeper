#include <stdint.h>

#define REG(addr) (*(volatile uint32_t *)(uintptr_t)(addr))

/* RP2350 peripheral bases */
enum {
  CLOCKS_BASE     = 0x40010000u,
  RESETS_BASE     = 0x40020000u,
  IO_BANK0_BASE   = 0x40028000u,
  PADS_BANK0_BASE = 0x40038000u,
  XOSC_BASE       = 0x40048000u,
  UART0_BASE      = 0x40070000u,
  ADC_BASE        = 0x400A0000u,
  SIO_BASE        = 0xD0000000u,
  SYST_CSR        = 0xE000E010u,
  SYST_RVR        = 0xE000E014u,
  SYST_CVR        = 0xE000E018u
};

/* RP2350 v3 board pinout (docs/rp2350-bringup.md & rp2350-connections.md) */
enum {
  PIN_GPS_TX    = 0,
  PIN_GPS_RX    = 1,
  PIN_GPS_PWR_N = 2,
  PIN_GPS_RST_N = 3,
  PIN_SDA       = 4,
  PIN_SCL       = 5,
  PIN_ENC_A     = 6,
  PIN_ENC_B     = 7,
  PIN_ENC_SW    = 8,
  PIN_BACK      = 9,
  PIN_MOTOR     = 10,
  PIN_PIEZO     = 11,
  PIN_SPI_MISO  = 12,
  PIN_RF_CS     = 13,
  PIN_SPI_SCK   = 14,
  PIN_SPI_MOSI  = 15,
  PIN_RF_RST    = 16,
  PIN_RF_BUSY   = 17,
  PIN_RF_DIO1   = 18,
  PIN_LCD_CS    = 19,
  PIN_LCD_A0    = 20,
  PIN_LCD_RST   = 21,
  PIN_LCD_BL    = 22,
  PIN_BAT_ADC   = 26,
  PIN_VBUS_ADC  = 27
};

/* Sensor addresses & IDs */
enum {
  ACC_ADDR = 0x19,
  ACC_WHO  = 0x0F,
  ACC_ID   = 0x11, /* SC7A20H */
  MAG_ADDR = 0x2C,
  MAG_WHO  = 0x00,
  MAG_ID   = 0x80, /* QMC5883P */
  RF_SYNC  = 0x1424
};

static uint8_t fb[1024];
static int acc_id = -1, mag_id = -1, rf_id = -1;
static int acc_x, acc_y, acc_z;
static int mag_x, mag_y, mag_z;
static int acc_ready, mag_ready;
static uint32_t gps_bytes, gps_dollars;
static int gps_uart_ok;
static uint8_t i2c_found[8];
static int i2c_found_n;
static uint32_t bat_mv, vbus_mv;

/* --- Timing --- */

static int xosc_ok;

/* Busy-wait delay. Approximate: CPU clock is whatever the bootrom left running. */
static void delay_us(uint32_t us) {
  for (volatile uint32_t i = 0; i < us * 20u; i++) {}
}

static void delay_ms(uint32_t ms) {
  while (ms--) delay_us(1000u);
}

/* --- GPIO (SIO) --- */

static void pad_cfg(unsigned pin, uint32_t pad_val, uint32_t func) {
  /* Clear ISO (bit 8) on RP2350 pads */
  REG(PADS_BANK0_BASE + 0x04u + pin * 4u) = pad_val & ~(1u << 8);
  REG(IO_BANK0_BASE + 0x04u + pin * 8u) = func;
}

/* RP2350 SIO interleaves the GPIO_HI registers: OUT_SET 0x18, OUT_CLR 0x20, OE_SET 0x38, OE_CLR 0x40. */
static void pin_out(unsigned pin, int val) {
  if (val) REG(SIO_BASE + 0x018u) = 1u << pin;
  else     REG(SIO_BASE + 0x020u) = 1u << pin;
  REG(SIO_BASE + 0x038u) = 1u << pin;
  pad_cfg(pin, (1u << 6) | (1u << 4), 5u); /* IE | 4mA drive, SIO */
}

static void pin_in_up(unsigned pin) {
  REG(SIO_BASE + 0x040u) = 1u << pin;
  pad_cfg(pin, (1u << 6) | (1u << 3), 5u); /* IE | PUE, SIO */
}

static void pin_in_hi_z(unsigned pin) {
  REG(SIO_BASE + 0x040u) = 1u << pin;
  pad_cfg(pin, (1u << 6), 5u); /* IE, no pull */
}

static void pin_set(unsigned pin) { REG(SIO_BASE + 0x018u) = 1u << pin; }
static void pin_clr(unsigned pin) { REG(SIO_BASE + 0x020u) = 1u << pin; }
static int  pin_read(unsigned pin) { return (int)((REG(SIO_BASE + 0x004u) >> pin) & 1u); }

/* --- Bit-banged SPI (shared between ST7567 LCD and HT-RA62 SX1262) --- */

static uint8_t spi_xfer(uint8_t out) {
  uint8_t in = 0;
  for (int i = 7; i >= 0; i--) {
    if ((out >> i) & 1u) pin_set(PIN_SPI_MOSI);
    else                 pin_clr(PIN_SPI_MOSI);
    pin_set(PIN_SPI_SCK);
    delay_us(1);
    in = (uint8_t)((in << 1) | (uint8_t)pin_read(PIN_SPI_MISO));
    pin_clr(PIN_SPI_SCK);
    delay_us(1);
  }
  return in;
}

/* --- ST7567 128x64 LCD --- */

static void lcd_cmd(uint8_t c) {
  pin_clr(PIN_LCD_A0);
  pin_clr(PIN_LCD_CS);
  spi_xfer(c);
  pin_set(PIN_LCD_CS);
}

static void lcd_init(void) {
  pin_set(PIN_LCD_BL);
  pin_clr(PIN_LCD_RST);
  delay_ms(10);
  pin_set(PIN_LCD_RST);
  delay_ms(10);
  lcd_cmd(0xE2);
  delay_ms(5);
  lcd_cmd(0xA2);
  lcd_cmd(0xA0);
  lcd_cmd(0xC8);
  lcd_cmd(0xA4);
  lcd_cmd(0xA6);
  lcd_cmd(0x40);
  lcd_cmd(0x22); /* resistor ratio; 0x20 / 0x25 stayed black on the Feather */
  lcd_cmd(0x81);
  lcd_cmd(0x34); /* contrast */
  lcd_cmd(0x2F);
  delay_ms(50);
  lcd_cmd(0xAF);
}

static void lcd_flush(void) {
  for (int page = 0; page < 8; page++) {
    lcd_cmd((uint8_t)(0xB0u + (unsigned)page));
    lcd_cmd(0x10);
    lcd_cmd(0x00);
    pin_set(PIN_LCD_A0);
    pin_clr(PIN_LCD_CS);
    for (int x = 0; x < 128; x++) spi_xfer(fb[page * 128 + x]);
    pin_set(PIN_LCD_CS);
  }
}

/* --- Bit-banged I2C0 (open-drain on GPIO4 SDA, GPIO5 SCL) --- */

static void i2c_sda_hi(void) { REG(SIO_BASE + 0x040u) = 1u << PIN_SDA; }
static void i2c_sda_lo(void) { pin_clr(PIN_SDA); REG(SIO_BASE + 0x038u) = 1u << PIN_SDA; }
static void i2c_scl_hi(void) { REG(SIO_BASE + 0x040u) = 1u << PIN_SCL; }
static void i2c_scl_lo(void) { pin_clr(PIN_SCL); REG(SIO_BASE + 0x038u) = 1u << PIN_SCL; }

static void i2c_init(void) {
  pin_in_up(PIN_SDA);
  pin_in_up(PIN_SCL);
}

static void i2c_start(void) {
  i2c_sda_hi(); i2c_scl_hi(); delay_us(5);
  i2c_sda_lo(); delay_us(5);
  i2c_scl_lo(); delay_us(5);
}

static void i2c_stop(void) {
  i2c_sda_lo(); delay_us(5);
  i2c_scl_hi(); delay_us(5);
  i2c_sda_hi(); delay_us(5);
}

static int i2c_write_byte(uint8_t b) {
  for (int i = 7; i >= 0; i--) {
    if ((b >> i) & 1u) i2c_sda_hi();
    else               i2c_sda_lo();
    delay_us(4);
    i2c_scl_hi(); delay_us(5);
    i2c_scl_lo(); delay_us(2);
  }
  i2c_sda_hi(); delay_us(4);
  i2c_scl_hi(); delay_us(5);
  int ack = !pin_read(PIN_SDA);
  i2c_scl_lo(); delay_us(2);
  return ack;
}

static uint8_t i2c_read_byte(int ack) {
  uint8_t b = 0;
  i2c_sda_hi();
  for (int i = 7; i >= 0; i--) {
    delay_us(4);
    i2c_scl_hi(); delay_us(5);
    b = (uint8_t)((b << 1) | (uint8_t)pin_read(PIN_SDA));
    i2c_scl_lo(); delay_us(2);
  }
  if (ack) i2c_sda_lo(); else i2c_sda_hi();
  delay_us(4);
  i2c_scl_hi(); delay_us(5);
  i2c_scl_lo();
  i2c_sda_hi();
  return b;
}

static int i2c_write_reg(uint8_t addr, uint8_t reg, uint8_t val) {
  i2c_start();
  int ok = i2c_write_byte((uint8_t)(addr << 1)) &&
           i2c_write_byte(reg) &&
           i2c_write_byte(val);
  i2c_stop();
  return ok;
}

static int i2c_read_regs(uint8_t addr, uint8_t reg, uint8_t *buf, int n) {
  i2c_start();
  if (!i2c_write_byte((uint8_t)(addr << 1)) || !i2c_write_byte(reg)) {
    i2c_stop();
    return 0;
  }
  i2c_start();
  if (!i2c_write_byte((uint8_t)((addr << 1) | 1u))) {
    i2c_stop();
    return 0;
  }
  for (int i = 0; i < n; i++) buf[i] = i2c_read_byte(i + 1 < n);
  i2c_stop();
  return 1;
}

static void i2c_scan(void) {
  i2c_found_n = 0;
  for (uint8_t addr = 0x08u; addr <= 0x77u; addr++) {
    i2c_start();
    int ack = i2c_write_byte((uint8_t)(addr << 1));
    i2c_stop();
    if (ack && i2c_found_n < 8) i2c_found[i2c_found_n++] = addr;
  }
}

/* --- Radio (HT-RA62 / SX1262 sync word probe) --- */

static int rf_wait_busy(uint32_t us) {
  while (us--) {
    if (!pin_read(PIN_RF_BUSY)) return 1;
    delay_us(1);
  }
  return 0;
}

static int rf_probe(void) {
  pin_clr(PIN_RF_RST);
  delay_ms(2);
  pin_set(PIN_RF_RST);
  delay_ms(5);
  if (!rf_wait_busy(50000u)) return -1;
  pin_clr(PIN_RF_CS);
  spi_xfer(0x1Du); /* ReadRegister */
  spi_xfer(0x07u);
  spi_xfer(0x40u);
  spi_xfer(0x00u); /* status */
  uint8_t hi = spi_xfer(0x00u);
  uint8_t lo = spi_xfer(0x00u);
  pin_set(PIN_RF_CS);
  return (int)(((unsigned)hi << 8) | lo);
}

/* --- GPS (ATGM336H on UART0, 9600 8N1) --- */

static void gps_init(void) {
  pin_in_hi_z(PIN_GPS_RST_N);
  pin_in_hi_z(PIN_GPS_TX);
  pin_out(PIN_GPS_PWR_N, 0); /* low = GPS power on */
  pad_cfg(PIN_GPS_RX, (1u << 6) | (1u << 3), 2u); /* UART0 RX */
  REG(UART0_BASE + 0x30u) = 0u;
  REG(UART0_BASE + 0x24u) = 78u;   /* 12e6 / (16 * 9600) = 78.125 */
  REG(UART0_BASE + 0x28u) = 8u;
  REG(UART0_BASE + 0x2Cu) = (3u << 5) | (1u << 4); /* 8N1 | FEN */
  REG(UART0_BASE + 0x30u) = (1u << 9) | (1u << 0); /* RXE | UARTEN */
  /* Readback test: a UART still held in reset ignores writes and reads 0. */
  gps_uart_ok = REG(UART0_BASE + 0x24u) == 78u;
}

static void gps_pump(void) {
  while ((REG(UART0_BASE + 0x18u) & (1u << 4)) == 0u) {
    uint8_t b = (uint8_t)(REG(UART0_BASE + 0x00u) & 0xFFu);
    gps_bytes++;
    if (b == '$') gps_dollars++;
  }
}

/* --- ADC (GPIO26=ADC0 BAT_ADC, GPIO27=ADC1 VBUS_DET) --- */

static int adc_ok;

static int adc_wait_ready(void) {
  for (uint32_t i = 0; i < 10000u; i++) {
    if (REG(ADC_BASE + 0x00u) & (1u << 8)) return 1;
    delay_us(1);
  }
  return 0;
}

static void adc_init(void) {
  /* Disable digital IE/pulls, clear ISO */
  REG(PADS_BANK0_BASE + 0x04u + PIN_BAT_ADC * 4u) = (1u << 7);
  REG(PADS_BANK0_BASE + 0x04u + PIN_VBUS_ADC * 4u) = (1u << 7);
  REG(ADC_BASE + 0x00u) = 1u; /* EN */
  adc_ok = adc_wait_ready();
}

static uint32_t adc_read_mv(unsigned ch) {
  if (!adc_ok) return 0;
  REG(ADC_BASE + 0x00u) = 1u | (1u << 2) | (ch << 12);
  if (!adc_wait_ready()) return 0;
  uint32_t raw = REG(ADC_BASE + 0x04u) & 0xFFFu;
  return (raw * 3300u) / 4095u;
}

/* --- Compact 3x5 / 5x7 font & drawing --- */

static const uint8_t FONT5X7[][5] = {
  /* 0x20 ' ' */ {0x00,0x00,0x00,0x00,0x00},
  /* 0x21 '!' */ {0x00,0x00,0x5F,0x00,0x00},
  /* 0x22 '"' */ {0x00,0x07,0x00,0x07,0x00},
  /* 0x23 '#' */ {0x14,0x7F,0x14,0x7F,0x14},
  /* 0x24 '$' */ {0x24,0x2A,0x7F,0x2A,0x12},
  /* 0x25 '%' */ {0x23,0x13,0x08,0x64,0x62},
  /* 0x26 '&' */ {0x36,0x49,0x55,0x22,0x50},
  /* 0x27 ''' */ {0x00,0x05,0x03,0x00,0x00},
  /* 0x28 '(' */ {0x00,0x1C,0x22,0x41,0x00},
  /* 0x29 ')' */ {0x00,0x41,0x22,0x1C,0x00},
  /* 0x2A '*' */ {0x14,0x08,0x3E,0x08,0x14},
  /* 0x2B '+' */ {0x08,0x08,0x3E,0x08,0x08},
  /* 0x2C ',' */ {0x00,0x50,0x30,0x00,0x00},
  /* 0x2D '-' */ {0x08,0x08,0x08,0x08,0x08},
  /* 0x2E '.' */ {0x00,0x60,0x60,0x00,0x00},
  /* 0x2F '/' */ {0x20,0x10,0x08,0x04,0x02},
  /* 0x30 '0' */ {0x3E,0x51,0x49,0x45,0x3E},
  /* 0x31 '1' */ {0x00,0x42,0x7F,0x40,0x00},
  /* 0x32 '2' */ {0x42,0x61,0x51,0x49,0x46},
  /* 0x33 '3' */ {0x21,0x41,0x45,0x4B,0x31},
  /* 0x34 '4' */ {0x18,0x14,0x12,0x7F,0x10},
  /* 0x35 '5' */ {0x27,0x45,0x45,0x45,0x39},
  /* 0x36 '6' */ {0x3C,0x4A,0x49,0x49,0x30},
  /* 0x37 '7' */ {0x01,0x71,0x09,0x05,0x03},
  /* 0x38 '8' */ {0x36,0x49,0x49,0x49,0x36},
  /* 0x39 '9' */ {0x06,0x49,0x49,0x29,0x1E},
  /* 0x3A ':' */ {0x00,0x36,0x36,0x00,0x00},
  /* 0x3B ';' */ {0x00,0x56,0x36,0x00,0x00},
  /* 0x3C '<' */ {0x08,0x14,0x22,0x41,0x00},
  /* 0x3D '=' */ {0x14,0x14,0x14,0x14,0x14},
  /* 0x3E '>' */ {0x00,0x41,0x22,0x14,0x08},
  /* 0x3F '?' */ {0x02,0x01,0x51,0x09,0x06},
  /* 0x40 '@' */ {0x32,0x49,0x79,0x41,0x3E},
  /* 0x41 'A' */ {0x7E,0x11,0x11,0x11,0x7E},
  /* 0x42 'B' */ {0x7F,0x49,0x49,0x49,0x36},
  /* 0x43 'C' */ {0x3E,0x41,0x41,0x41,0x22},
  /* 0x44 'D' */ {0x7F,0x41,0x41,0x22,0x1C},
  /* 0x45 'E' */ {0x7F,0x49,0x49,0x49,0x41},
  /* 0x46 'F' */ {0x7F,0x09,0x09,0x09,0x01},
  /* 0x47 'G' */ {0x3E,0x41,0x49,0x49,0x7A},
  /* 0x48 'H' */ {0x7F,0x08,0x08,0x08,0x7F},
  /* 0x49 'I' */ {0x00,0x41,0x7F,0x41,0x00},
  /* 0x4A 'J' */ {0x20,0x40,0x41,0x3F,0x01},
  /* 0x4B 'K' */ {0x7F,0x08,0x14,0x22,0x41},
  /* 0x4C 'L' */ {0x7F,0x40,0x40,0x40,0x40},
  /* 0x4D 'M' */ {0x7F,0x02,0x0C,0x02,0x7F},
  /* 0x4E 'N' */ {0x7F,0x04,0x08,0x10,0x7F},
  /* 0x4F 'O' */ {0x3E,0x41,0x41,0x41,0x3E},
  /* 0x50 'P' */ {0x7F,0x09,0x09,0x09,0x06},
  /* 0x51 'Q' */ {0x3E,0x41,0x51,0x21,0x5E},
  /* 0x52 'R' */ {0x7F,0x09,0x19,0x29,0x46},
  /* 0x53 'S' */ {0x46,0x49,0x49,0x49,0x31},
  /* 0x54 'T' */ {0x01,0x01,0x7F,0x01,0x01},
  /* 0x55 'U' */ {0x3F,0x40,0x40,0x40,0x3F},
  /* 0x56 'V' */ {0x1F,0x20,0x40,0x20,0x1F},
  /* 0x57 'W' */ {0x3F,0x40,0x38,0x40,0x3F},
  /* 0x58 'X' */ {0x63,0x14,0x08,0x14,0x63},
  /* 0x59 'Y' */ {0x07,0x08,0x70,0x08,0x07},
  /* 0x5A 'Z' */ {0x61,0x51,0x49,0x45,0x43}
};

static void px(int x, int y) {
  if ((unsigned)x >= 128u || (unsigned)y >= 64u) return;
  fb[(y >> 3) * 128 + x] |= (uint8_t)(1u << (y & 7));
}

static void text(int x, int y, const char *s) {
  while (*s) {
    char c = *s++;
    if (c >= 'a' && c <= 'z') c = (char)(c - 'a' + 'A');
    if (c < 0x20 || c > 0x5A) c = ' ';
    const uint8_t *g = FONT5X7[c - 0x20];
    for (int col = 0; col < 5; col++) {
      uint8_t bits = g[col];
      for (int row = 0; row < 7; row++) {
        if ((bits >> row) & 1u) px(x + col, y + row);
      }
    }
    x += 6;
  }
}

static char *copy(char *d, const char *s) {
  while (*s) *d++ = *s++;
  return d;
}

static char *hex2(char *d, unsigned v) {
  static const char H[] = "0123456789ABCDEF";
  *d++ = H[(v >> 4) & 0xFu];
  *d++ = H[v & 0xFu];
  return d;
}

static char *hex4(char *d, unsigned v) {
  d = hex2(d, v >> 8);
  return hex2(d, v);
}

static char *udec(char *d, uint32_t v) {
  char tmp[12];
  int n = 0;
  if (v == 0) { *d++ = '0'; return d; }
  while (v > 0) { tmp[n++] = (char)('0' + (v % 10u)); v /= 10u; }
  while (n--) *d++ = tmp[n];
  return d;
}

static char *sdec(char *d, int v) {
  if (v < 0) { *d++ = '-'; v = -v; }
  else       { *d++ = '+'; }
  return udec(d, (uint32_t)v);
}

/* --- Sensor polling --- */

static void probe_sensors(void) {
  uint8_t b[6];

  /* SC7A20H accelerometer */
  if (i2c_read_regs(ACC_ADDR, ACC_WHO, b, 1)) {
    acc_id = b[0];
    if (!acc_ready && acc_id == ACC_ID) {
      i2c_write_reg(ACC_ADDR, 0x20, 0x57); /* 100 Hz, XYZ en */
      i2c_write_reg(ACC_ADDR, 0x23, 0x80); /* BDU */
      acc_ready = 1;
    }
    if (acc_ready && i2c_read_regs(ACC_ADDR, 0x28 | 0x80, b, 6)) {
      acc_x = (int16_t)((b[1] << 8) | b[0]) >> 4;
      acc_y = (int16_t)((b[3] << 8) | b[2]) >> 4;
      acc_z = (int16_t)((b[5] << 8) | b[4]) >> 4;
    }
  } else {
    acc_id = -1;
  }

  /* QMC5883P magnetometer */
  if (i2c_read_regs(MAG_ADDR, MAG_WHO, b, 1)) {
    mag_id = b[0];
    if (!mag_ready && mag_id == MAG_ID) {
      i2c_write_reg(MAG_ADDR, 0x29, 0x06);
      i2c_write_reg(MAG_ADDR, 0x0B, 0x08);
      i2c_write_reg(MAG_ADDR, 0x0A, 0xCD);
      mag_ready = 1;
    }
    if (mag_ready && i2c_read_regs(MAG_ADDR, 0x01, b, 6)) {
      mag_x = (int16_t)((b[1] << 8) | b[0]);
      mag_y = (int16_t)((b[3] << 8) | b[2]);
      mag_z = (int16_t)((b[5] << 8) | b[4]);
    }
  } else {
    mag_id = -1;
    i2c_scan();
  }

  /* Radio sync word */
  if (rf_id != RF_SYNC) rf_id = rf_probe();

  /* Battery (2:1 divider -> *2) and VBUS_DET */
  bat_mv  = adc_read_mv(0) * 2u;
  vbus_mv = adc_read_mv(1);
}

static void draw_screen(void) {
  char row[32];
  char *p;

  for (int i = 0; i < 1024; i++) fb[i] = 0;
  for (int x = 0; x < 128; x++) { px(x, 0); px(x, 63); }
  for (int y = 0; y < 64; y++)  { px(0, y); px(127, y); }

  /* Row 0: Header + Battery & USB */
  p = copy(row, "RP2350 B");
  p = udec(p, bat_mv / 1000u); *p++ = '.';
  p = udec(p, (bat_mv % 1000u) / 100u); *p++ = 'V';
  p = copy(p, vbus_mv > 1500u ? " USB" : " BAT");
  *p = 0;
  text(3, 3, row);

  /* Row 1: Encoder & Back button (0 = pressed/closed, 1 = open) */
  p = copy(row, "A:"); *p++ = pin_read(PIN_ENC_A) ? '1' : '0';
  p = copy(p, " B:");  *p++ = pin_read(PIN_ENC_B) ? '1' : '0';
  p = copy(p, " S:");  *p++ = pin_read(PIN_ENC_SW) ? '1' : '0';
  p = copy(p, " K:");  *p++ = pin_read(PIN_BACK) ? '1' : '0';
  *p = 0;
  text(3, 13, row);

  /* Row 2: Accelerometer */
  p = copy(row, "ACC ");
  if (acc_id < 0) p = copy(p, "--");
  else {
    p = hex2(p, (unsigned)acc_id);
    p = copy(p, " "); p = sdec(p, acc_x / 10);
    p = copy(p, " "); p = sdec(p, acc_y / 10);
  }
  *p = 0;
  text(3, 23, row);

  /* Row 3: Magnetometer */
  p = copy(row, "MAG ");
  if (mag_id < 0) {
    p = copy(p, "--");
    for (int i = 0; i < i2c_found_n && i < 4; i++) {
      *p++ = ' ';
      p = hex2(p, i2c_found[i]);
    }
  } else {
    p = hex2(p, (unsigned)mag_id);
    p = copy(p, " "); p = sdec(p, mag_x / 100);
    p = copy(p, " "); p = sdec(p, mag_y / 100);
  }
  *p = 0;
  text(3, 33, row);

  /* Row 4: Radio */
  p = copy(row, "RF  ");
  if (rf_id < 0) {
    p = copy(p, "--");
    p = copy(p, pin_read(PIN_RF_BUSY) ? " B1" : " B0"); /* BUSY level */
  } else {
    p = hex4(p, (unsigned)rf_id);
    p = copy(p, rf_id == RF_SYNC ? " OK" : " NO");
  }
  *p = 0;
  text(3, 43, row);

  /* Row 5: GPS */
  p = copy(row, "GPS ");
  if (!gps_uart_ok) p = copy(p, "UART-RST ");
  p = udec(p, gps_bytes);
  p = copy(p, " $");
  p = udec(p, gps_dollars);
  p = copy(p, pin_read(PIN_GPS_RX) ? " R1" : " R0"); /* live RX line level */
  *p = 0;
  text(3, 53, row);
}

/* Runs on the bootrom's clocks: backlight on + one motor buzz proves the image runs. */
static void early_alive(void) {
  uint32_t mask = (1u << 6) | (1u << 9); /* IO_BANK0, PADS_BANK0 */
  REG(RESETS_BASE + 0x00u) &= ~mask;
  for (uint32_t i = 0; i < 1000000u; i++) {
    if ((REG(RESETS_BASE + 0x08u) & mask) == mask) break;
  }
  pin_out(PIN_LCD_BL, 1);
  pin_out(PIN_MOTOR, 1);
  for (volatile uint32_t i = 0; i < 3000000u; i++) {}
  pin_out(PIN_MOTOR, 0);
}

/* --- Clocks (12 MHz XOSC), each step reported on the LCD --- */

static void stage(int row, const char *name) {
  text(3, 3 + row * 10, name);
  lcd_flush();
}

static void stage_done(int row, const char *result) {
  text(51, 3 + row * 10, result);
  lcd_flush();
}

static int wait_bits(uint32_t addr, uint32_t mask) {
  for (uint32_t i = 0; i < 1000000u; i++) {
    if ((REG(addr) & mask) == mask) return 1;
  }
  return 0;
}

/* Previous run stalled after CLK_REF switched: CLK_SYS write is skipped, CPU stays on the bootrom clock. */
static void clocks_init(void) {
  stage(1, "XOSC");
  REG(XOSC_BASE + 0x0Cu) = 47u;            /* ~1 ms startup at 12 MHz */
  REG(XOSC_BASE + 0x00u) = 0x00FABAA0u;    /* ENABLE | 1_15MHZ */
  xosc_ok = wait_bits(XOSC_BASE + 0x04u, 1u << 31);
  stage_done(1, xosc_ok ? "OK" : "FAIL");

  if (xosc_ok) {
    stage(2, "REF");
    REG(CLOCKS_BASE + 0x30u) = 2u;         /* CLK_REF = XOSC */
    stage_done(2, wait_bits(CLOCKS_BASE + 0x38u, 1u << 2) ? "OK" : "FAIL");
  }

  stage(3, "SYS");
  stage_done(3, "SKIP");

  /* Aux muxes: disable, select, enable. XOSC if up, else clk_sys. */
  REG(CLOCKS_BASE + 0x48u) = 0u;
  REG(CLOCKS_BASE + 0x6Cu) = 0u;
  delay_us(10);
  REG(CLOCKS_BASE + 0x48u) = (1u << 11) | ((xosc_ok ? 4u : 0u) << 5); /* CLK_PERI */
  REG(CLOCKS_BASE + 0x6Cu) = (1u << 11) | ((xosc_ok ? 3u : 2u) << 5); /* CLK_ADC */

  /* Unreset ADC(0), UART0(26) */
  uint32_t mask = (1u << 0) | (1u << 26);
  REG(RESETS_BASE + 0x00u) &= ~mask;
  wait_bits(RESETS_BASE + 0x08u, mask);
}

int main(void) {
  early_alive();

  /* Safe defaults */
  pin_out(PIN_MOTOR, 0);
  pin_out(PIN_PIEZO, 0);
  pin_out(PIN_SPI_SCK, 0);
  pin_out(PIN_SPI_MOSI, 0);
  pin_in_up(PIN_SPI_MISO);
  pin_out(PIN_LCD_CS, 1);
  pin_out(PIN_LCD_A0, 1);
  pin_out(PIN_LCD_RST, 1);
  pin_out(PIN_LCD_BL, 1);
  pin_out(PIN_RF_CS, 1);
  pin_out(PIN_RF_RST, 1);
  pin_in_up(PIN_RF_BUSY);
  pin_in_up(PIN_RF_DIO1);
  pin_in_up(PIN_ENC_A);
  pin_in_up(PIN_ENC_B);
  pin_in_up(PIN_ENC_SW);
  pin_in_up(PIN_BACK);

  lcd_init();
  for (int i = 0; i < 1024; i++) fb[i] = 0;
  stage(0, "RP2350 BOOT");

  clocks_init();

  /* Second buzz: clocks_init returned. */
  pin_out(PIN_MOTOR, 1);
  delay_ms(150);
  pin_out(PIN_MOTOR, 0);
  delay_ms(1500);

  i2c_init();
  adc_init();
  gps_init();

  for (;;) {
    probe_sensors();
    draw_screen();
    lcd_flush();
    for (int i = 0; i < 200; i++) {
      gps_pump();
      delay_ms(1);
    }
  }
}
