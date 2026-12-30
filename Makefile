BIN := target/release/hyprwps
CARGO_BINDIR := $(HOME)/.cargo/bin
LOCAL_BINDIR := $(HOME)/.local/bin

ifeq ($(origin BINDIR), undefined)
ifeq ($(origin PREFIX), undefined)
BINDIR :=
else
BINDIR := $(PREFIX)/bin
endif
endif

.PHONY: build test install uninstall

build:
	cargo build --release

test:
	cargo test

install: build
	dest='$(DESTDIR)'; \
	dir='$(BINDIR)'; \
	if [ -z "$$dir" ]; then \
	  if [ -d '$(CARGO_BINDIR)' ]; then \
	    dir='$(CARGO_BINDIR)'; \
	  else \
	    dir='$(LOCAL_BINDIR)'; \
	    install -d "$$dest$$dir"; \
	  fi; \
	else \
	  install -d "$$dest$$dir"; \
	fi; \
	install -m 755 '$(BIN)' "$$dest$$dir/hyprwps"; \
	rm -f "$$dest$$dir/cwps"

uninstall:
	dest='$(DESTDIR)'; \
	dir='$(BINDIR)'; \
	if [ -z "$$dir" ]; then \
	  if [ -d '$(CARGO_BINDIR)' ]; then \
	    dir='$(CARGO_BINDIR)'; \
	  else \
	    dir='$(LOCAL_BINDIR)'; \
	  fi; \
	fi; \
	rm -f "$$dest$$dir/hyprwps" "$$dest$$dir/cwps"
