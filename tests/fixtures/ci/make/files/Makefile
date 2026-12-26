VERSION := 1.2.0
SOURCES = $(wildcard src/*.c)

.PHONY: all ci lint test build deploy fmt fmt-check

all: build

ci: lint fmt-check test ## everything a pull request needs

lint: build/config.h
	@cppcheck src

fmt-check:
	clang-format --dry-run -Werror $(SOURCES)

fmt:
	clang-format -i $(SOURCES)

test: build
	./build/tests

build: build/config.h
	cc -o build/tests $(SOURCES)

build/config.h:
	mkdir -p build
	./configure > $@

deploy: test
	scp build/tests server.example.com:
