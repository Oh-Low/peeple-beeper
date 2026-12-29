#include "feather_board.h"

#include "feather_hal.h"
#include "pitch.h"
#include "sx1262_setup.h"

#include <string.h>

#define REG(addr) (*(volatile uint32_t *)(uintptr_t)(addr))

enum {
  CLOCKS_BASE = 0x40010000u,
  RESETS_BASE = 0x40020000u,
  IO_BANK0_BASE = 0x40028000u,
  PADS_BANK0_BASE = 0x40038000u,
  XOSC_BASE = 0x40048000u,
  UART0_BASE = 0x40070000u,
  ADC_BASE = 0x400A0000u,
  PWM_BASE = 0x400A8000u,
  TRNG_BASE = 0x400F0000u,
  SIO_BASE = 0xD0000000u,
  SYST_CSR = 0xE000E010u,
  SYST_RVR = 0xE000E014u,
  SYST_CVR = 0xE000E018u
};

/* docs/rp2350-connections.md */
enum {
  PIN_GPS_TX = 0,
  PIN_GPS_RX = 1,
  PIN_GPS_PWR_N = 2,
  PIN_GPS_RST_N = 3,
  PIN_SDA = 4,
  PIN_SCL = 5,
  PIN_ENC_A = 6,
  PIN_ENC_B = 7,
  PIN_ENC_SW = 8,
  PIN_BACK = 9,
  PIN_MOTOR = 10,
  PIN_PIEZO = 11,
  PIN_SPI_MISO = 12,
  PIN_RF_CS = 13,
  PIN_SPI_SCK = 14,
  PIN_SPI_MOSI = 15,
  PIN_RF_RST = 16,
  PIN_RF_BUSY = 17,
  PIN_RF_DIO1 = 18,
  PIN_LCD_CS = 19,
  PIN_LCD_A0 = 20,
  PIN_LCD_RST = 21,
  PIN_LCD_BL = 22,
  PIN_BAT_ADC = 26,
  PIN_VBUS_ADC = 27
};

enum {
  RESET_ADC = 1u << 0,
  RESET_IO_BANK0 = 1u << 6,
  RESET_PADS_BANK0 = 1u << 9,
  RESET_PWM = 1u << 16,
  RESET_TRNG = 1u << 25,
  RESET_UART0 = 1u << 26
};

enum {
  LCD_RATIO = 0x22,
  LCD_EV = 0x34,
  SYNC_REG = 0x0740,
  ACC_ADDR = 0x19,
  ACC_ID = 0x11, /* SC7A20H */
  MAG_ADDR = 0x2C,
  MAG_ID = 0x80, /* QMC5883P */
  TICK_HZ = 12000000u,
  TICK_RELOAD = TICK_HZ / 1000u - 1u
};

static volatile uint32_t ms_count;
static volatile int sample_on;
static volatile int gps_run;
static int sys_ok;
static int radio_ok;
static int acc_ok;
static int mag_ok;
static int adc_ok;
static uint32_t vibe_until;
static int vibe_on;
static uint32_t beep_until;
static int beep_run;
static uint16_t beep_want;
static uint16_t beep_top;
static uint16_t glide_from_hz;
static uint16_t glide_to_hz;
static uint16_t glide_ms;
static uint32_t glide_at;

static uint8_t enc_prev;
static int enc_acc;
static encoder_event_t enc_q[8];
static volatile uint8_t enc_h, enc_t;
static int raw_sw, stable_sw, raw_back, stable_back;
static uint32_t sw_since, back_since;
static volatile int back_edge;

static uint8_t gps_ring[512];
static volatile uint16_t gps_h, gps_t;

static void board_sample(void);
static void battery_note(void);
static void beep_service(void);
static void vibe_service(void);

/* --- GPIO --- */

static void pad_cfg(unsigned pin, uint32_t pad, uint32_t func) {
  REG(PADS_BANK0_BASE + 0x04u + pin * 4u) = pad & ~(1u << 8); /* clear ISO */
  REG(IO_BANK0_BASE + 0x04u + pin * 8u) = func;
}

/* RP2350 SIO interleaves the GPIO_HI registers: OUT_SET 0x18, OUT_CLR 0x20, OE_SET 0x38, OE_CLR 0x40. */
static void pin_set(unsigned pin) { REG(SIO_BASE + 0x018u) = 1u << pin; }
static void pin_clr(unsigned pin) { REG(SIO_BASE + 0x020u) = 1u << pin; }
static int pin_get(unsigned pin) { return (int)((REG(SIO_BASE + 0x004u) >> pin) & 1u); }
static void oe_set(unsigned pin) { REG(SIO_BASE + 0x038u) = 1u << pin; }
static void oe_clr(unsigned pin) { REG(SIO_BASE + 0x040u) = 1u << pin; }

static void drive(unsigned pin, int high) {
  if (high) pin_set(pin);
  else pin_clr(pin);
  oe_set(pin);
  pad_cfg(pin, (1u << 6) | (1u << 4), 5u); /* IE | 4 mA, SIO */
}

static void pullup(unsigned pin) {
  oe_clr(pin);
  pad_cfg(pin, (1u << 6) | (1u << 3), 5u); /* IE | PUE, SIO */
}

static void hi_z(unsigned pin) {
  oe_clr(pin);
  pad_cfg(pin, 1u << 6, 5u);
}

/* Open drain: OUT stays 0, OE pulls low, released the pull-ups win. */
static void od_low(unsigned pin) {
  pin_clr(pin);
  oe_set(pin);
}
static void od_release(unsigned pin) { oe_clr(pin); }

void board_backlight(bool on) { drive(PIN_LCD_BL, on); }

void fault_blink(void) {
  __asm volatile("cpsid i" ::: "memory");
  for (;;) {
    pin_set(PIN_LCD_BL);
    oe_set(PIN_LCD_BL);
    for (volatile uint32_t i = 0; i < 200000u; i++) {
    }
    pin_clr(PIN_LCD_BL);
    for (volatile uint32_t i = 0; i < 200000u; i++) {
    }
  }
}

/* --- Time: SysTick at 1 kHz on clk_sys = 12 MHz XOSC --- */

typedef struct {
  uint32_t prev;
  uint32_t ticks;
} watch_t;

static void watch_start(watch_t *w) {
  w->prev = REG(SYST_CVR);
  w->ticks = 0;
}

/* Counts down across reloads without the interrupt, so it also works with IRQs masked. */
static uint32_t watch_us(watch_t *w) {
  uint32_t cur = REG(SYST_CVR);
  w->ticks += w->prev >= cur ? w->prev - cur : w->prev + TICK_RELOAD + 1u - cur;
  w->prev = cur;
  return w->ticks / (TICK_HZ / 1000000u);
}

static void delay_us(uint32_t us) {
  watch_t w;
  watch_start(&w);
  while (watch_us(&w) < us) board_sample();
}

static void delay_ms(uint32_t ms) {
  while (ms--) delay_us(1000u);
}

static uint32_t rtc_ms(void) { return ms_count; }

static int wait_bits(uint32_t addr, uint32_t mask) {
  for (uint32_t i = 0; i < 1000000u; i++) {
    if ((REG(addr) & mask) == mask) return 1;
  }
  return 0;
}

static void unreset(uint32_t mask) {
  REG(RESETS_BASE + 0x00u) &= ~mask;
  wait_bits(RESETS_BASE + 0x08u, mask);
}

static void clocks_init(void) {
  REG(XOSC_BASE + 0x0Cu) = 47u;         /* ~1 ms startup at 12 MHz */
  REG(XOSC_BASE + 0x00u) = 0x00FABAA0u; /* ENABLE | 1_15MHZ */
  if (wait_bits(XOSC_BASE + 0x04u, 1u << 31)) {
    REG(CLOCKS_BASE + 0x30u) = 2u; /* CLK_REF = XOSC */
    if (wait_bits(CLOCKS_BASE + 0x38u, 1u << 2)) {
      /* Clear SRC alone: rewriting AUXSRC while the aux mux is selected hung bring-up. */
      REG(CLOCKS_BASE + 0x3Cu) &= ~1u; /* CLK_SYS = clk_ref */
      sys_ok = wait_bits(CLOCKS_BASE + 0x44u, 1u);
    }
  }
  /* Aux muxes: disable, select XOSC, enable. */
  REG(CLOCKS_BASE + 0x48u) = 0u;
  REG(CLOCKS_BASE + 0x6Cu) = 0u;
  for (volatile int i = 0; i < 100; i++) {
  }
  REG(CLOCKS_BASE + 0x48u) = (1u << 11) | (4u << 5); /* CLK_PERI */
  REG(CLOCKS_BASE + 0x6Cu) = (1u << 11) | (3u << 5); /* CLK_ADC */
  unreset(RESET_ADC | RESET_PWM | RESET_TRNG | RESET_UART0);
}

static void systick_start(void) {
  REG(SYST_RVR) = TICK_RELOAD;
  REG(SYST_CVR) = 0u;
  REG(SYST_CSR) = 7u; /* ENABLE | TICKINT | CLKSOURCE = clk_sys */
}

/* --- Encoder, buttons, GPS bytes: sampled from the 1 kHz tick --- */

static void enc_push(encoder_event_t ev) {
  uint8_t next = (uint8_t)((enc_h + 1u) & 7u);
  if (next == enc_t) return;
  enc_q[enc_h] = ev;
  enc_h = next;
}

static void note_edge(int *raw, int *stable, uint32_t *since, int down, int is_back) {
  uint32_t now = ms_count;
  if (down != *raw) {
    *raw = down;
    *since = now;
  }
  if ((uint32_t)(now - *since) < 20u || *stable == *raw) return;
  *stable = *raw;
  if (is_back) {
    if (down) back_edge = 1;
    return;
  }
  enc_push(down ? ENC_PRESS : ENC_RELEASE);
}

static uint8_t enc_state(void) {
  return (uint8_t)((pin_get(PIN_ENC_A) ? 2u : 0u) | (pin_get(PIN_ENC_B) ? 1u : 0u));
}

static void note_encoder(void) {
  static const int8_t step_for[16] = {0, -1, 1, 0, 1, 0, 0, -1, -1, 0, 0, 1, 0, 1, -1, 0};
  uint8_t now = enc_state();
  int step;
  if (now == enc_prev) return;
  step = step_for[(enc_prev << 2) | now];
  enc_prev = now;
  if (!step) return;
  enc_acc += step;
  if (enc_acc >= 4) {
    enc_acc = 0;
    enc_push(ENC_CW);
  } else if (enc_acc <= -4) {
    enc_acc = 0;
    enc_push(ENC_CCW);
  }
}

void SysTick_Handler(void) {
  ms_count++;
  if (gps_run) {
    while ((REG(UART0_BASE + 0x18u) & (1u << 4)) == 0u) { /* !RXFE */
      uint8_t b = (uint8_t)REG(UART0_BASE + 0x00u);
      uint16_t next = (uint16_t)((gps_h + 1u) % sizeof gps_ring);
      if (next != gps_t) {
        gps_ring[gps_h] = b;
        gps_h = next;
      }
    }
  }
  if (!sample_on) return;
  note_encoder();
  note_edge(&raw_sw, &stable_sw, &sw_since, !pin_get(PIN_ENC_SW), 0);
  note_edge(&raw_back, &stable_back, &back_since, !pin_get(PIN_BACK), 1);
}

static void gps_pump(void) {
  while (gps_t != gps_h) {
    uint8_t b = gps_ring[gps_t];
    gps_t = (uint16_t)((gps_t + 1u) % sizeof gps_ring);
    feather_gps_push_byte(b);
  }
}

static void board_sample(void) {
  gps_pump();
  beep_service();
  vibe_service();
}

static void gpio_init(void) {
  drive(PIN_SPI_SCK, 0);
  drive(PIN_SPI_MOSI, 0);
  pullup(PIN_SPI_MISO);
  drive(PIN_LCD_CS, 1);
  drive(PIN_LCD_A0, 1);
  drive(PIN_LCD_RST, 1);
  drive(PIN_RF_CS, 1);
  drive(PIN_RF_RST, 1);
  pullup(PIN_RF_BUSY);
  pullup(PIN_RF_DIO1);
  pullup(PIN_ENC_A);
  pullup(PIN_ENC_B);
  pullup(PIN_ENC_SW);
  pullup(PIN_BACK);
  drive(PIN_MOTOR, 0);
  drive(PIN_PIEZO, 0);
  pullup(PIN_SDA);
  pullup(PIN_SCL);
  drive(PIN_GPS_PWR_N, 0); /* low runs the receiver */
  hi_z(PIN_GPS_RST_N);     /* never drive high */
  hi_z(PIN_GPS_TX);
  raw_sw = stable_sw = !pin_get(PIN_ENC_SW);
  raw_back = stable_back = !pin_get(PIN_BACK);
  sw_since = back_since = ms_count;
  enc_prev = enc_state();
  sample_on = 1;
}

/* --- LCD and radio share bit-banged SPI1; at 12 MHz the CPU is slower than either part. --- */

static uint8_t spi_byte(uint8_t value) {
  uint8_t got = 0;
  for (int i = 0; i < 8; i++) {
    if (value & 0x80u) pin_set(PIN_SPI_MOSI);
    else pin_clr(PIN_SPI_MOSI);
    value = (uint8_t)(value << 1);
    pin_set(PIN_SPI_SCK);
    got = (uint8_t)((got << 1) | (pin_get(PIN_SPI_MISO) ? 1u : 0u));
    pin_clr(PIN_SPI_SCK);
  }
  return got;
}

static void lcd_cmd(uint8_t command) {
  pin_set(PIN_RF_CS);
  pin_clr(PIN_LCD_A0);
  pin_clr(PIN_LCD_CS);
  spi_byte(command);
  pin_set(PIN_LCD_CS);
}

static void lcd_init(void) {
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
  lcd_cmd(LCD_RATIO);
  lcd_cmd(0x81);
  lcd_cmd(LCD_EV);
  lcd_cmd(0x2F);
  delay_ms(50);
  lcd_cmd(0xAF);
}

void board_flush(const uint8_t *fb) {
  if (!fb) return;
  for (int page = 0; page < 8; page++) {
    lcd_cmd((uint8_t)(0xB0 | page));
    lcd_cmd(0x10);
    lcd_cmd(0x00);
    pin_set(PIN_RF_CS);
    pin_set(PIN_LCD_A0);
    pin_clr(PIN_LCD_CS);
    for (int col = 0; col < 128; col++) spi_byte(fb[page * 128 + col]);
    pin_set(PIN_LCD_CS);
  }
}

/* --- I2C0 bit-banged on GPIO4 / GPIO5 --- */

static int scl_high(void) {
  od_release(PIN_SCL);
  for (int i = 0; i < 1000; i++) {
    if (pin_get(PIN_SCL)) return 1;
    delay_us(1);
  }
  return 0;
}

static void i2c_start(void) {
  od_release(PIN_SDA);
  scl_high();
  delay_us(5);
  od_low(PIN_SDA);
  delay_us(5);
  od_low(PIN_SCL);
}

static void i2c_stop(void) {
  od_low(PIN_SDA);
  delay_us(5);
  scl_high();
  delay_us(5);
  od_release(PIN_SDA);
  delay_us(5);
}

static int i2c_write(uint8_t value) {
  int ack;
  for (int i = 0; i < 8; i++) {
    if (value & 0x80u) od_release(PIN_SDA);
    else od_low(PIN_SDA);
    value = (uint8_t)(value << 1);
    delay_us(5);
    if (!scl_high()) return 0;
    delay_us(5);
    od_low(PIN_SCL);
  }
  od_release(PIN_SDA);
  delay_us(5);
  if (!scl_high()) return 0;
  ack = !pin_get(PIN_SDA);
  delay_us(5);
  od_low(PIN_SCL);
  return ack;
}

static int i2c_read(int ack) {
  int value = 0;
  od_release(PIN_SDA);
  for (int i = 0; i < 8; i++) {
    value <<= 1;
    if (!scl_high()) return -1;
    if (pin_get(PIN_SDA)) value |= 1;
    delay_us(5);
    od_low(PIN_SCL);
    delay_us(5);
  }
  if (ack) od_low(PIN_SDA);
  else od_release(PIN_SDA);
  delay_us(5);
  if (!scl_high()) return -1;
  delay_us(5);
  od_low(PIN_SCL);
  od_release(PIN_SDA);
  return value;
}

static int i2c_write_reg(uint8_t addr, uint8_t reg, uint8_t value) {
  int ok;
  i2c_start();
  ok = i2c_write((uint8_t)(addr << 1)) && i2c_write(reg) && i2c_write(value);
  i2c_stop();
  return ok;
}

static int i2c_read_regs(uint8_t addr, uint8_t reg, uint8_t *dst, int n) {
  i2c_start();
  if (!i2c_write((uint8_t)(addr << 1)) || !i2c_write(reg)) {
    i2c_stop();
    return 0;
  }
  i2c_start();
  if (!i2c_write((uint8_t)((addr << 1) | 1u))) {
    i2c_stop();
    return 0;
  }
  for (int i = 0; i < n; i++) {
    int value = i2c_read(i + 1 < n);
    if (value < 0) {
      i2c_stop();
      return 0;
    }
    dst[i] = (uint8_t)value;
  }
  i2c_stop();
  return 1;
}

static int whoami(uint8_t addr, uint8_t reg) {
  uint8_t value = 0;
  if (!i2c_read_regs(addr, reg, &value, 1)) return -1;
  return value;
}

static void sensors_init(void) {
  if (whoami(ACC_ADDR, 0x0F) == ACC_ID && i2c_write_reg(ACC_ADDR, 0x20, 0x57) && /* 100 Hz, XYZ */
      i2c_write_reg(ACC_ADDR, 0x23, 0x88))                                        /* BDU | HR, ±2 g */
    acc_ok = 1;
  if (whoami(MAG_ADDR, 0x00) == MAG_ID && i2c_write_reg(MAG_ADDR, 0x29, 0x06) && /* axis signs */
      i2c_write_reg(MAG_ADDR, 0x0B, 0x08) &&                                     /* set/reset, 8 G */
      i2c_write_reg(MAG_ADDR, 0x0A, 0xCD))                                       /* normal, 200 Hz */
    mag_ok = 1;
}

/* --- Heading and accelerometer --- */

static int isqrt(int64_t n) {
  int64_t x, y;
  if (n <= 0) return 0;
  x = n;
  y = (x + 1) / 2;
  while (y < x) {
    x = y;
    y = (x + n / x) / 2;
  }
  return (int)x;
}

static int atan2_deg(int y, int x) {
  int neg = 0;
  int angle;
  int den;
  if (x == 0 && y == 0) return 0;
  if (y < 0) {
    neg = 1;
    y = -y;
  }
  if (x >= 0) {
    den = x + y;
    if (den == 0) den = 1;
    angle = 45 - ((x - y) * 45) / den;
  } else {
    den = y - x;
    if (den == 0) den = 1;
    angle = 135 - ((x + y) * 45) / den;
  }
  if (angle < 0) angle = 0;
  if (angle > 180) angle = 180;
  return neg ? -angle : angle;
}

static int16_t le16(const uint8_t *p) { return (int16_t)((uint16_t)p[0] | ((uint16_t)p[1] << 8)); }

static bool motor_running(void) { return vibe_until != 0 && (int32_t)(vibe_until - rtc_ms()) > 0; }

/* Uncalibrated: no hard-iron offset or mounting correction for this board yet. */
bool board_heading(heading_sample_t *out) {
  uint8_t acc[6];
  uint8_t mag[6];
  int ax, ay, az, mx, my;
  int64_t mag2;
  int64_t one_g = 16384;
  int deg;
  if (!out) return false;
  memset(out, 0, sizeof *out);
  if (!acc_ok || !mag_ok) return false;
  if (!i2c_read_regs(ACC_ADDR, 0x28 | 0x80, acc, 6)) return false;
  if (!i2c_read_regs(MAG_ADDR, 0x01, mag, 6)) return false;
  ax = le16(acc);
  ay = le16(acc + 2);
  az = le16(acc + 4);
  mx = le16(mag);
  my = le16(mag + 2);
  mag2 = (int64_t)ax * ax + (int64_t)ay * ay + (int64_t)az * az;
  deg = atan2_deg(mx, my);
  if (deg < 0) deg += 360;
  out->tilt_deg = atan2_deg(isqrt((int64_t)ax * ax + (int64_t)ay * ay), az < 0 ? -az : az);
  out->still = mag2 > (one_g * 85 / 100) * (one_g * 85 / 100) && mag2 < (one_g * 115 / 100) * (one_g * 115 / 100);
  out->motor = motor_running();
  out->heading_deg = deg;
  return true;
}

static int milli_g(int counts) {
  int32_t v = (int32_t)counts * 1000 / 16384;
  if (v > 32767) return 32767;
  if (v < -32768) return -32768;
  return (int)v;
}

bool board_accel(accel_sample_t *out) {
  uint8_t acc[6];
  if (!out) return false;
  memset(out, 0, sizeof *out);
  if (!acc_ok) return false;
  if (!i2c_read_regs(ACC_ADDR, 0x28 | 0x80, acc, 6)) return false;
  out->x = (int16_t)milli_g(le16(acc));
  out->y = (int16_t)milli_g(le16(acc + 2));
  out->z = (int16_t)milli_g(le16(acc + 4));
  out->motor = motor_running();
  return true;
}

/* --- SX1262 in the HT-RA62 --- */

static int wait_busy(uint32_t us) {
  watch_t w;
  watch_start(&w);
  while (pin_get(PIN_RF_BUSY)) {
    board_sample();
    if (watch_us(&w) > us) return 0;
  }
  return 1;
}

static void radio_begin(void) {
  pin_set(PIN_LCD_CS);
  pin_clr(PIN_RF_CS);
}

static void radio_end(void) { pin_set(PIN_RF_CS); }

/* BUSY rises as late as 600 ns after NSS. A sooner read looks idle. */
static int radio_written(void) {
  radio_end();
  delay_us(2);
  return wait_busy(100000);
}

static int radio_write(const uint8_t *bytes, int n) {
  if (!wait_busy(20000)) return 0;
  radio_begin();
  for (int i = 0; i < n; i++) spi_byte(bytes[i]);
  return radio_written();
}

static int radio_read(uint8_t cmd, uint8_t *dst, int n) {
  if (!wait_busy(20000)) return 0;
  radio_begin();
  spi_byte(cmd);
  spi_byte(0x00);
  for (int i = 0; i < n; i++) dst[i] = spi_byte(0x00);
  radio_end();
  return 1;
}

/* NSS wakes a duty-cycle sleep. */
static void radio_wake(void) {
  if (!pin_get(PIN_RF_BUSY)) return;
  radio_begin();
  delay_us(1);
  radio_end();
  wait_busy(30000);
}

static void radio_listen(void) {
  const uint8_t standby[2] = {0x80, 0x00};
  const uint8_t rx[4] = {0x82, 0xFF, 0xFF, 0xFF};
  radio_wake();
  if (!radio_write(standby, 2)) return;
  radio_write(rx, 4);
}

static void radio_init(void) {
  uint8_t sync[2];
  pin_clr(PIN_RF_RST);
  delay_us(200);
  pin_set(PIN_RF_RST);
  if (!wait_busy(100000)) return;
  if (!sx1262_setup(radio_write, 0x00)) return;
  radio_begin();
  spi_byte(0x1D);
  spi_byte((uint8_t)(SYNC_REG >> 8));
  spi_byte((uint8_t)SYNC_REG);
  spi_byte(0x00);
  sync[0] = spi_byte(0x00);
  sync[1] = spi_byte(0x00);
  radio_end();
  (void)sync;
  radio_ok = 1;
  radio_listen();
}

/* The receiver stays in continuous receive. */
void board_radio_continuous(bool on) { (void)on; }

void board_radio_send(const uint8_t *bytes, size_t len, bool whisper) {
  const uint8_t standby[2] = {0x80, 0x00};
  const uint8_t clear[3] = {0x02, 0xFF, 0xFF};
  const uint8_t tx[4] = {0x83, 0x00, 0x00, 0x00};
  uint8_t txp[3];
  uint8_t irq[2];
  uint16_t flags;
  uint32_t start;
  if (!radio_ok || !bytes || len == 0) return;
  if (len > RAW_FRAME_MAX) len = RAW_FRAME_MAX;
  radio_wake();
  if (!radio_write(standby, 2)) {
    radio_listen();
    return;
  }
  txp[0] = 0x8E;
  txp[1] = whisper ? 0xF7 : 21;
  txp[2] = 0x04;
  if (!radio_write(txp, 3)) {
    radio_listen();
    return;
  }
  if (!sx1262_packet_len(radio_write, (uint8_t)len)) {
    sx1262_packet_len(radio_write, 0xFF);
    radio_listen();
    return;
  }
  radio_begin();
  spi_byte(0x0E);
  spi_byte(0x00);
  for (size_t i = 0; i < len; i++) spi_byte(bytes[i]);
  if (!radio_written()) {
    sx1262_packet_len(radio_write, 0xFF);
    radio_listen();
    return;
  }
  radio_write(clear, 3);
  if (!radio_write(tx, 4)) {
    sx1262_packet_len(radio_write, 0xFF);
    radio_listen();
    return;
  }
  start = rtc_ms();
  for (;;) {
    board_sample();
    if ((uint32_t)(rtc_ms() - start) > 1000u) break;
    if (!radio_read(0x12, irq, 2)) continue;
    flags = (uint16_t)(((uint16_t)irq[0] << 8) | irq[1]);
    if (flags & 0x0001u) break; /* TxDone */
    if (flags & 0x0200u) break; /* Timeout */
  }
  radio_write(clear, 3);
  sx1262_packet_len(radio_write, 0xFF);
  radio_listen();
}

bool board_radio_poll(raw_frame_t *out) {
  const uint8_t clear[3] = {0x02, 0xFF, 0xFF};
  uint8_t irq[2];
  uint8_t stat[2];
  uint8_t pkt[3];
  uint16_t flags;
  int n;
  if (!out || !radio_ok) return false;
  if (pin_get(PIN_RF_BUSY)) return false;
  if (!radio_read(0x12, irq, 2)) return false;
  flags = (uint16_t)(((uint16_t)irq[0] << 8) | irq[1]);
  if ((flags & 0x0242u) == 0) return false;
  if ((flags & 0x0040u) || (flags & 0x0002u) == 0) { /* CRC error, or no RxDone */
    radio_write(clear, 3);
    radio_listen();
    return false;
  }
  if (!radio_read(0x13, stat, 2)) return false;
  n = stat[0];
  if (n <= 0 || n > RAW_FRAME_MAX) {
    radio_write(clear, 3);
    radio_listen();
    return false;
  }
  if (!wait_busy(20000)) return false;
  radio_begin();
  spi_byte(0x1E);
  spi_byte(stat[1]);
  spi_byte(0x00);
  for (int i = 0; i < n; i++) out->bytes[i] = spi_byte(0x00);
  radio_end();
  if (!radio_read(0x14, pkt, 3)) {
    radio_write(clear, 3);
    radio_listen();
    return false;
  }
  radio_write(clear, 3);
  radio_listen();
  out->len = (uint8_t)n;
  out->rssi = (int8_t)(-((int)pkt[0]) / 2);
  out->received_ms = rtc_ms();
  return true;
}

/* --- GPS: ATGM336H on UART0 RX (GPIO1), 9600 8N1 from clk_peri = 12 MHz --- */

static void gps_start(void) {
  pad_cfg(PIN_GPS_RX, (1u << 6) | (1u << 3), 2u); /* IE | PUE, UART0 RX */
  REG(UART0_BASE + 0x30u) = 0u;
  REG(UART0_BASE + 0x24u) = 78u; /* 12e6 / (16 * 9600) = 78.125 */
  REG(UART0_BASE + 0x28u) = 8u;
  REG(UART0_BASE + 0x2Cu) = (3u << 5) | (1u << 4); /* 8N1 | FIFO */
  REG(UART0_BASE + 0x30u) = (1u << 9) | (1u << 0); /* RXE | UARTEN */
  gps_run = 1;
}

void board_gps_power(bool on) { drive(PIN_GPS_PWR_N, !on); }

/* --- NVM: top 128 KB of flash, written through the bootrom with XIP off --- */

enum {
  FLASH_XIP = 0x10000000u,
  NVM_OFFS = 0x1E0000u,
  NVM_SPAN = 0x20000u,
  NVM_MAGIC = 0x50424E76u,
  FLASH_SECTOR = 4096u,
  FLASH_PAGE = 256u
};

typedef void (*rom_void_fn)(void);
typedef void (*rom_erase_fn)(uint32_t offs, size_t count, uint32_t block_size, uint8_t block_cmd);
typedef void (*rom_program_fn)(uint32_t offs, const uint8_t *data, size_t count);
typedef void *(*rom_lookup_fn)(uint32_t code, uint32_t mask);

typedef struct {
  rom_void_fn connect;
  rom_void_fn exit_xip;
  rom_erase_fn erase;
  rom_program_fn program;
  rom_void_fn flush;
  rom_void_fn enter_xip;
} rom_flash_t;

static rom_flash_t rom;
static int rom_ok;
static uint8_t nvm_stage[FLASH_PAGE] __attribute__((aligned(4)));

static void *rom_func(char a, char b) {
  uintptr_t table = 0x16u;
  __asm volatile("" : "+r"(table)); /* GCC flags any constant pointer near zero */
  rom_lookup_fn lookup = (rom_lookup_fn)(uintptr_t) * (const volatile uint16_t *)table;
  return lookup((uint32_t)(uint8_t)a | ((uint32_t)(uint8_t)b << 8), 0x0004u); /* ARM Secure */
}

static void rom_init(void) {
  rom.connect = (rom_void_fn)rom_func('I', 'F');
  rom.exit_xip = (rom_void_fn)rom_func('E', 'X');
  rom.erase = (rom_erase_fn)rom_func('R', 'E');
  rom.program = (rom_program_fn)rom_func('R', 'P');
  rom.flush = (rom_void_fn)rom_func('F', 'C');
  rom.enter_xip = (rom_void_fn)rom_func('C', 'X');
  rom_ok = rom.connect && rom.exit_xip && rom.erase && rom.program && rom.flush && rom.enter_xip;
}

/* Runs from RAM with IRQs masked: nothing here may touch flash. Volatile stores keep
   the compiler from turning the fill loops into a memset call. */
__attribute__((noinline, section(".ramfunc"))) static void nvm_write_ram(const rom_flash_t *r, uint32_t erase_len,
                                                                          const uint8_t *bytes, uint32_t len) {
  volatile uint8_t *stage = nvm_stage;
  uint32_t full = len & ~(FLASH_PAGE - 1u);
  uint32_t i;
  uint32_t magic = len ? NVM_MAGIC : 0xFFFFFFFFu;
  r->connect();
  r->exit_xip();
  r->erase(NVM_OFFS, erase_len, 1u << 16, 0xD8);
  if (full) r->program(NVM_OFFS + FLASH_PAGE, bytes, full);
  if (len > full) {
    for (i = 0; i < FLASH_PAGE; i++) stage[i] = i < len - full ? bytes[full + i] : 0xFFu;
    r->program(NVM_OFFS + FLASH_PAGE + full, nvm_stage, FLASH_PAGE);
  }
  for (i = 0; i < FLASH_PAGE; i++) stage[i] = 0xFFu;
  for (i = 0; i < 4; i++) {
    stage[i] = (uint8_t)(magic >> (8 * i));
    stage[4 + i] = (uint8_t)(len >> (8 * i));
  }
  r->program(NVM_OFFS, nvm_stage, FLASH_PAGE);
  r->flush();
  r->enter_xip();
}

static uint32_t rd32(const volatile uint8_t *p) {
  return (uint32_t)p[0] | ((uint32_t)p[1] << 8) | ((uint32_t)p[2] << 16) | ((uint32_t)p[3] << 24);
}

size_t board_nvm_load(uint8_t *out, size_t max) {
  const volatile uint8_t *base = (const volatile uint8_t *)(uintptr_t)(FLASH_XIP + NVM_OFFS);
  uint32_t magic = rd32(base);
  uint32_t len = rd32(base + 4);
  if (magic != NVM_MAGIC || len > NVM_BYTES || len > max) return 0;
  if (len) memcpy(out, (const void *)(uintptr_t)(FLASH_XIP + NVM_OFFS + FLASH_PAGE), len);
  return len;
}

bool board_nvm_save(const uint8_t *bytes, size_t len) {
  /* Called through a pointer: RAM is out of BL range from flash. */
  void (*volatile write)(const rom_flash_t *, uint32_t, const uint8_t *, uint32_t) = nvm_write_ram;
  uint32_t erase_len;
  if (len > NVM_BYTES || (len && !bytes) || !rom_ok) return false;
  erase_len = (FLASH_PAGE + (uint32_t)len + FLASH_SECTOR - 1u) & ~(FLASH_SECTOR - 1u);
  if (erase_len > NVM_SPAN) return false;
  __asm volatile("cpsid i" ::: "memory");
  write(&rom, erase_len, bytes, (uint32_t)len);
  __asm volatile("cpsie i" ::: "memory");
  return true;
}

/* --- Entropy: TRNG, mixed with timer jitter in case the TRNG never fills --- */

enum {
  TRNG_ICR = 0x108u,
  TRNG_CONFIG = 0x10Cu,
  TRNG_VALID = 0x110u,
  TRNG_EHR = 0x114u,
  TRNG_SRC_EN = 0x12Cu,
  TRNG_SAMPLE_CNT = 0x130u
};

static uint8_t trng_pool[24];
static int trng_left;
static int trng_fails;

static int trng_refill(void) {
  watch_t w;
  if (trng_fails >= 3) return 0;
  REG(TRNG_BASE + TRNG_ICR) = 0xFFFFFFFFu;
  REG(TRNG_BASE + TRNG_CONFIG) = 0u;
  REG(TRNG_BASE + TRNG_SAMPLE_CNT) = 256u;
  REG(TRNG_BASE + TRNG_SRC_EN) = 1u;
  watch_start(&w);
  while (!(REG(TRNG_BASE + TRNG_VALID) & 1u)) {
    if (watch_us(&w) > 20000u) {
      REG(TRNG_BASE + TRNG_SRC_EN) = 0u;
      trng_fails++;
      return 0;
    }
  }
  for (int i = 0; i < 6; i++) {
    uint32_t v = REG(TRNG_BASE + TRNG_EHR + 4u * (uint32_t)i);
    for (int b = 0; b < 4; b++) trng_pool[i * 4 + b] = (uint8_t)(v >> (8 * b));
  }
  REG(TRNG_BASE + TRNG_SRC_EN) = 0u;
  REG(TRNG_BASE + TRNG_ICR) = 0xFFFFFFFFu;
  trng_left = (int)sizeof trng_pool;
  return 1;
}

static uint8_t jitter_byte(void) {
  uint32_t acc = 0;
  for (int i = 0; i < 8; i++) {
    REG(ADC_BASE + 0x00u) = 1u | (1u << 2); /* EN | START_ONCE, ch 0 */
    while (!(REG(ADC_BASE + 0x00u) & (1u << 8)) && adc_ok) {
    }
    acc = (acc << 3) ^ (acc >> 29) ^ REG(SYST_CVR) ^ REG(ADC_BASE + 0x04u);
  }
  return (uint8_t)(acc ^ (acc >> 8) ^ (acc >> 16) ^ (acc >> 24));
}

void board_random_fill(uint8_t *buf, size_t len) {
  for (size_t i = 0; i < len; i++) {
    uint8_t t = 0;
    if (trng_left > 0 || trng_refill()) t = trng_pool[--trng_left];
    buf[i] = (uint8_t)(t ^ jitter_byte());
  }
}

/* --- Battery: ADC0 is half the cell, ADC1 is VBUS_DET. 1200 mAh pack, 200 mA charge. --- */

static void adc_init(void) {
  REG(PADS_BANK0_BASE + 0x04u + PIN_BAT_ADC * 4u) = 1u << 7; /* OD, no IE, ISO clear */
  REG(PADS_BANK0_BASE + 0x04u + PIN_VBUS_ADC * 4u) = 1u << 7;
  REG(ADC_BASE + 0x00u) = 1u;
  adc_ok = wait_bits(ADC_BASE + 0x00u, 1u << 8);
}

static int adc_mv(unsigned ch) {
  if (!adc_ok) return -1;
  REG(ADC_BASE + 0x00u) = 1u | (1u << 2) | (ch << 12);
  if (!wait_bits(ADC_BASE + 0x00u, 1u << 8)) return -1;
  return (int)((REG(ADC_BASE + 0x04u) & 0xFFFu) * 3300u / 4095u);
}

static uint8_t lipo_pct(int mv) {
  static const int v[] = {3400, 3650, 3730, 3770, 3790, 3800, 3820, 3870, 3920, 4000, 4110, 4150, 4200};
  static const int p[] = {0, 5, 10, 20, 30, 40, 50, 60, 70, 80, 90, 95, 100};
  if (mv <= v[0]) return 0;
  if (mv >= v[12]) return 100;
  for (int i = 0; i < 12; i++) {
    if (mv <= v[i + 1]) return (uint8_t)(p[i] + (mv - v[i]) * (p[i + 1] - p[i]) / (v[i + 1] - v[i]));
  }
  return 100;
}

static int trimmed_mv(const int *mv, int n) {
  int tmp[30];
  int drop, sum;
  for (int i = 0; i < n; i++) tmp[i] = mv[i];
  for (int i = 1; i < n; i++) {
    int v = tmp[i];
    int j = i;
    while (j > 0 && tmp[j - 1] > v) {
      tmp[j] = tmp[j - 1];
      j--;
    }
    tmp[j] = v;
  }
  drop = n / 10;
  sum = 0;
  for (int i = drop; i < n - drop; i++) sum += tmp[i];
  return sum / (n - drop * 2);
}

static int mv_ring[30];
static int mv_n;
static int mv_head;
static battery_t bat_last;
static uint32_t bat_at;
static int bat_tried;
static int bat_have;
static int bat_shown;
static int bat_ratchet;

static void battery_note(void) {
  int mv, avg, pct, usb, vbus;
  uint32_t now = rtc_ms();
  if (bat_tried && (uint32_t)(now - bat_at) < 1000u) return;
  bat_at = now;
  bat_tried = 1;
  mv = adc_mv(0);
  if (mv < 0) return;
  mv *= 2;
  vbus = adc_mv(1);
  mv_ring[mv_head] = mv;
  mv_head = (mv_head + 1) % 30;
  if (mv_n < 30) mv_n++;
  avg = trimmed_mv(mv_ring, mv_n);
  pct = avg >= 3000 ? lipo_pct(avg) : 0;
  usb = vbus > 1500 && avg >= 3000;
  if (!bat_ratchet) {
    bat_shown = pct;
    bat_ratchet = mv_n >= 30;
  } else if (usb ? pct > bat_shown : pct < bat_shown) {
    bat_shown = pct;
  }
  memset(&bat_last, 0, sizeof bat_last);
  bat_last.pct = (uint8_t)bat_shown;
  if (usb && bat_shown < 100) {
    bat_last.charging = true;
    bat_last.minutes = (uint16_t)((100 - bat_shown) * 36 / 10);
    if (bat_last.minutes == 0) bat_last.minutes = 1;
  }
  bat_have = 1;
}

bool board_battery(battery_t *out) {
  if (!out || !bat_have) return false;
  *out = bat_last;
  return true;
}

/* --- Piezo on GPIO11 = PWM slice 5 channel B, clocked from clk_sys --- */

enum { PWM_SLICE = 5u, PWM_CSR = 0x00u, PWM_DIV = 0x04u, PWM_CTR = 0x08u, PWM_CC = 0x0Cu, PWM_TOP = 0x10u };

static uint32_t pwm_reg(uint32_t off) { return PWM_BASE + PWM_SLICE * 0x14u + off; }

static void beep_hw_on(uint16_t hz) {
  uint32_t top;
  if (!hz) hz = hal_note_hz(NOTE_B7);
  top = TICK_HZ / hz - 1u;
  if (top < 40u) top = 40u;
  if (top > 65535u) top = 65535u;
  if (beep_run && beep_top == (uint16_t)top) return;
  beep_top = (uint16_t)top;
  /* Retune in place. Stopping the pin to change pitch would drop a slide. */
  REG(pwm_reg(PWM_TOP)) = beep_top;
  REG(pwm_reg(PWM_CC)) = ((uint32_t)(beep_top + 1u) / 2u) << 16;
  if (beep_run) return;
  beep_run = 1;
  REG(pwm_reg(PWM_DIV)) = 1u << 4; /* integer 1 */
  REG(pwm_reg(PWM_CTR)) = 0u;
  REG(pwm_reg(PWM_CSR)) = 1u;                         /* EN */
  pad_cfg(PIN_PIEZO, (1u << 6) | (1u << 4), 4u);     /* PWM */
}

static void beep_hw_off(void) {
  if (!beep_run) return;
  beep_run = 0;
  REG(pwm_reg(PWM_CSR)) = 0u;
  drive(PIN_PIEZO, 0);
}

static void beep_service(void) {
  int live = beep_until && (int32_t)(beep_until - rtc_ms()) > 0;
  if (live && glide_ms) beep_want = hal_glide_hz(glide_from_hz, glide_to_hz, rtc_ms() - glide_at, glide_ms);
  if (live) beep_hw_on(beep_want);
  else beep_hw_off();
}

static void vibe_service(void) {
  int live = motor_running();
  if (vibe_on == live) return;
  vibe_on = live;
  drive(PIN_MOTOR, live);
}

void board_vibe(uint16_t ms) {
  /* High runs the motor. Heading reads this same deadline. */
  vibe_until = ms ? rtc_ms() + ms : 0;
  vibe_service();
}

void board_tone(note_t note, uint16_t ms) {
  glide_ms = 0;
  if (!ms) {
    beep_until = 0;
    beep_service();
    return;
  }
  beep_want = hal_note_hz(note);
  beep_until = rtc_ms() + ms;
  beep_service();
}

void board_glide(note_t from, note_t to, uint16_t slide_ms, uint16_t ms) {
  if (!ms || !slide_ms || from == to) {
    board_tone(to, ms);
    return;
  }
  glide_from_hz = hal_note_hz(from);
  glide_to_hz = hal_note_hz(to);
  glide_ms = slide_ms > ms ? ms : slide_ms;
  glide_at = rtc_ms();
  beep_want = glide_from_hz;
  beep_until = glide_at + ms;
  beep_service();
}

void board_beep(uint16_t ms) { board_tone(NOTE_B7, ms); }

/* --- Entry points --- */

void board_init(void) {
  unreset(RESET_IO_BANK0 | RESET_PADS_BANK0);
  drive(PIN_LCD_BL, 1); /* lit before clocks: a dark glass under a lit lamp means clocks_init stalled */
  systick_start();
  clocks_init();
  (void)sys_ok;
  gpio_init();
  adc_init();
  lcd_init();
  sensors_init();
  radio_init();
  gps_start();
  rom_init();
}

void board_pump(void) {
  board_sample();
  battery_note();
}

encoder_event_t board_encoder_poll(void) {
  encoder_event_t ev;
  if (enc_t == enc_h) return ENC_NONE;
  ev = enc_q[enc_t];
  enc_t = (uint8_t)((enc_t + 1u) & 7u);
  return ev;
}

bool board_back_poll(void) {
  if (!back_edge) return false;
  back_edge = 0;
  return true;
}

uint32_t board_now_ms(void) {
  board_sample();
  return rtc_ms();
}
