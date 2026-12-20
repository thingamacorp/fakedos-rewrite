# Reverse-engineering notes

The port is reconstructed from the macOS build served at
<https://fakedos.com/> (downloaded 2026-11-10). The website advertises
version 2.0; the text embedded in the binary identifies it as 2.06.

The recovery tools target one specific executable:

    SHA-256 987ecefa4245af103b675a1567fed9868eb019b00d0b906acedac29ad38c00a0

`tools/check_original.py` rejects any other, because the tools use fixed
addresses.

## Method

The binary is a universal Mach-O with Swift symbols, reflection metadata and
original compilation-unit names intact. The analysis uses the x86-64 slice:

- disassembly with `llvm-objdump --macho`;
- Swift string literals resolved from the binary's own bytes (objdump's literal
  comments point 32 bytes before the actual text);
- bounded CPU emulation (Unicorn) of selected routines, with external calls
  intercepted, to recover output, tables and filesystem contents.

The original application is never executed. Everything here is static
evidence, not an observation of the program running on a Mac.
