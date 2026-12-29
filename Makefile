CARGO ?= cargo
# Neither chip's floating point is used, so these are the targets without it.
FEATHER_TARGET := thumbv7em-none-eabi
RP2350_TARGET := thumbv8m.main-none-eabi

.PHONY: test compare run check feather feather-wire-test rp2350 rp2350-wire-test targets \
  flash-feather flash-feather-wire-test flash-rp2350 flash-rp2350-wire-test preview

test:
	$(CARGO) test --workspace --exclude parity
	$(CARGO) test --release -p sim --test stack
	node --test tools/art-preview-extension/sprites.test.js

# Side by side with the C version, which is built from this repository's history.
compare:
	$(CARGO) test --release -p parity

run:
	$(CARGO) run --release -p bench

check:
	$(CARGO) clippy --workspace --all-targets -- -D warnings

# Downloads what Rust needs to build for the two chips. Once is enough.
targets:
	rustup target add $(FEATHER_TARGET) $(RP2350_TARGET)

# $(1) is the board, $(2) the program, and $(3) the chip.
define image
	$(CARGO) build --release -p $(1) --bin $(1)-$(2) --target $(3)
	mkdir -p build
	$(CARGO) run -q -p uf2 -- target/$(3)/release/$(1)-$(2) build/$(1)-$(2).uf2
endef

define flash
	@test -d /Volumes/$(2) || { echo "The $(2) drive is not here. $(3)"; exit 1; }
	cp -X build/$(1).uf2 /Volumes/$(2)/
endef

FEATHER_HOW := Double-tap the reset button on the Feather.
RP2350_HOW := Hold BOOTSEL (SW3) while plugging in USB, or hold it and tap RESET (SW4).

feather:
	$(call image,feather,pager,$(FEATHER_TARGET))

feather-wire-test:
	$(call image,feather,wire-test,$(FEATHER_TARGET))

rp2350:
	$(call image,rp2350,pager,$(RP2350_TARGET))

rp2350-wire-test:
	$(call image,rp2350,wire-test,$(RP2350_TARGET))

flash-feather: feather
	$(call flash,feather-pager,FTHR840BOOT,$(FEATHER_HOW))

flash-feather-wire-test: feather-wire-test
	$(call flash,feather-wire-test,FTHR840BOOT,$(FEATHER_HOW))

flash-rp2350: rp2350
	$(call flash,rp2350-pager,RP2350,$(RP2350_HOW))

flash-rp2350-wire-test: rp2350-wire-test
	$(call flash,rp2350-wire-test,RP2350,$(RP2350_HOW))

preview:
	python3 tools/art-preview-extension/package.py
