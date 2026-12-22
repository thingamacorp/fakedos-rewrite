//! Boot sequences recovered by running the original routines in an emulator
//! and recording their screen, delay and sound calls. Coordinates below are
//! zero-based (the original goto is one-based).
use super::{unix_date_string, Action, Interrupt, Machine, Mode};
use crate::settings::Effect;

/// runBiosPost's memory counter runs to this many K in steps of 256.
const MEMORY_K: u32 = 32768;

// The original literals are U+00DA, U+00B3, ... (the CP437 box codes read as
// Latin-1); the box characters they select are written here directly.
const BIOS_TABLE: [(&str, u64); 12] = [
    (
        "┌────────────────────────────────────────────────────────────────────────────┐",
        0,
    ),
    (
        "│ CPU-Type      : Pentium                   Base Memory   :      640 K       │",
        30,
    ),
    (
        "│ Co-Processor  : Installed                 Ext. Memory   :    31744 K       │",
        30,
    ),
    (
        "│ CPU Clock     : 166 Mhz                   Cache Memory  :      256 K       │",
        30,
    ),
    (
        "├────────────────────────────────────────────────────────────────────────────┤",
        0,
    ),
    (
        "│ Diskette Drive A : 1.44 MB, 3,5in.        Display Type      :  EGA/VGA     │",
        30,
    ),
    (
        "│ Diskette Drive B : None                    Serial Port(s)    :  3F8 2F8    │",
        30,
    ),
    (
        "│ Pri. Master Disk : User Type,  730 MB      Parallel Port(s)  :  3BC        │",
        30,
    ),
    (
        "│ Sec. Master Disk : User Type, 2111 MB                                      │",
        30,
    ),
    (
        "│ Pri. Slave Disk  : User Type, 1277 MB                                      │",
        30,
    ),
    (
        "│ Sec. Slave Disk  : None                                                    │",
        30,
    ),
    (
        "└────────────────────────────────────────────────────────────────────────────┘",
        2000,
    ),
];

/// debianBootSequence 0x100055690: GRUB menu rows.
const GRUB: [(usize, &str); 9] = [
    (1, "GNU GRUB  version 2.06"),
    (
        4,
        "+--------------------------------------------------------+",
    ),
    (
        6,
        "| Advanced options for Debian GNU/Linux                  |",
    ),
    (
        7,
        "| Memory test (memtest86+)                               |",
    ),
    (
        8,
        "+--------------------------------------------------------+",
    ),
    (10, "Use the ^ and v keys to select which entry"),
    (11, "is highlighted."),
    (12, "Press enter to boot the selected OS."),
    (14, "The highlighted entry will be executed"),
];

/// Kernel lines after "Loading initial ramdisk". Every line but the KVM one can
/// stall for an extra random time.
const KERNEL: [&str; 17] = [
    "[    0.000000] Linux version 6.1.0-13-amd64 (debian-kernel@lists.debian.org)",
    "[    0.000000]   (gcc-12 (Debian 12.2.0-14) 12.2.0) #1 SMP Debian 6.1.55-1",
    "[    0.000000] Command line: BOOT_IMAGE=/boot/vmlinuz-6.1.0-13-amd64 ro quiet",
    "[    0.000000] x86/fpu: Supporting XSAVE feature 0x001: 'x87 registers'",
    "[    0.000000] BIOS-provided physical RAM map:",
    "[    0.000000] BIOS-e820: [mem 0x00000000-0x0009fbff] usable",
    "[    0.000000] BIOS-e820: [mem 0x00100000-0xbffdffff] usable",
    "[    0.000000] NX (Execute Disable) protection: active",
    "[    0.000000] DMI: KVM/1.16.0, BIOS rel-1.16.0 04/01/2014",
    "[    0.000000] Hypervisor detected: KVM",
    "[    0.012000] CPU0: Intel Xeon (Skylake, IBRS) family: 0x6, model: 0x55",
    "[    0.038000] smpboot: Total of 4 processors activated (38400.00 BogoMIPS)",
    "[    0.082000] devtmpfs: initialized",
    "[    0.142000] ACPI: Added _OSI(Module Device)",
    "[    0.218000] PCI: Using configuration type 1 for base access",
    "[    0.341000] virtio_blk virtio2: [vda] 167772160 512-byte blocks (80.0 GiB)",
    "[    0.398000] EXT4-fs (vda1): mounted filesystem with ordered data mode.",
];

/// systemd "[  OK  ]" lines.
const UNITS: [&str; 41] = [
    "Created slice Slice /system/getty.slice.",
    "Created slice User and Session Slice.",
    "Started Dispatch Password Requests to Console Directory Watch.",
    "Started Forward Password Requests to Wall Directory Watch.",
    "Reached target Local Encrypted Volumes.",
    "Reached target Path Units.",
    "Reached target Slice Units.",
    "Reached target Swaps.",
    "Listening on Process Core Dump Socket.",
    "Listening on Journal Audit Socket.",
    "Listening on Journal Socket (/dev/log).",
    "Listening on Journal Socket.",
    "Listening on udev Control Socket.",
    "Listening on udev Kernel Socket.",
    "Mounted Huge Pages File System.",
    "Mounted POSIX Message Queue File System.",
    "Started Journal Service.",
    "Finished Apply Kernel Variables.",
    "Finished Create System Users.",
    "Finished Create Static Device Nodes in /dev.",
    "Reached target Local File Systems (Pre).",
    "Reached target Local File Systems.",
    "Started Daily apt download activities.",
    "Started Daily apt upgrade and clean activities.",
    "Started Daily Cleanup of Temporary Directories.",
    "Reached target Timer Units.",
    "Listening on D-Bus System Message Bus Socket.",
    "Reached target Sockets.",
    "Reached target Basic System.",
    "Started D-Bus System Message Bus.",
    "Started Network Time Synchronization.",
    "Reached target System Time Set.",
    "Reached target System Time Synchronized.",
    "Started OpenBSD Secure Shell server.",
    "Started Cron daemon.",
    "Started User Login Management.",
    "Started nginx - high performance web server.",
    "Started Postfix Mail Transport Agent.",
    "Started Regular background program processing daemon.",
    "Reached target Multi-User System.",
    "Finished Update UTMP about System Runlevel Changes.",
];

const MOTD: [&str; 8] = [
    "Linux srv-01 6.1.0-13-amd64 #1 SMP Debian 6.1.55-1 x86_64",
    "",
    "The programs included with the Debian GNU/Linux system are free software;",
    "the exact distribution terms for each program are described in the",
    "individual files in /usr/share/doc/*/copyright.",
    "",
    "Debian GNU/Linux comes with ABSOLUTELY NO WARRANTY, to the extent",
    "permitted by applicable law.",
];

/// The password debianLogin echoes as asterisks.
const PASSWORD: &str = "Tr0ub4dor-Server_2026!";

impl Machine {
    fn goto(&mut self, x: usize, y: usize) {
        self.queue.push_back(Action::Goto(x, y));
    }
    fn row(&mut self, y: usize, text: &str, fg: u8, bg: u8) {
        self.queue.push_back(Action::At(0, y, text.into(), fg, bg));
    }
    fn clear_row(&mut self, y: usize, text: &str) {
        self.row(y, &format!("{text:<80}"), 7, 0);
    }
    /// The original waits in repeated mydelay(100) calls.
    fn ticks(&mut self, count: usize) {
        for _ in 0..count {
            self.delay(100);
        }
    }

    /// runBiosPost 0x1000bedf0; bootDOSOnce 0x1000bf6a0 has the same code
    /// inline with a longer pause after the memory test.
    fn bios_post(&mut self, settle: usize, keys: Interrupt) {
        self.queue.push_back(Action::Listen(Some(keys)));
        self.ticks(20);
        self.goto(0, 22);
        self.write("Press DEL to enter SETUP");
        self.goto(0, 23);
        self.write("11/20/95-TRITON-PI-5XTP4-00");
        self.goto(0, 0);
        for line in [
            "  AWARD Modular BIOS v4.50PG",
            "  Copyright (C) 1994-95, Award Software, Inc.",
            "",
            "   403A0-0114",
            "",
            "  Pentium(R) CPU",
        ] {
            self.line(line);
        }
        for n in (0..=MEMORY_K).step_by(256) {
            self.clear_row(6, &format!("Memory Test : {n}K"));
            self.effect(Effect::MemoryTest, Action::Click);
            self.delay(30);
        }
        self.clear_row(6, &format!("Memory Test : {MEMORY_K}K OK"));
        self.ticks(settle);
        // POST beep, then the floppy recording.
        self.effect(Effect::PostBeep, Action::Tone(900.0, 100));
        self.delay(100);
        let floppy = Action::Sound("floppy_calibrate_long".into());
        self.effect(Effect::FloppyBoot, floppy);
        self.clear_row(22, "");
        self.clear_row(23, "");
    }

    /// bootDOSOnce 0x1000bf6a0.
    pub(super) fn dos_boot(&mut self) {
        self.bios_post(20, Interrupt::Post);
        self.goto(0, 8);
        self.line("  Award Plug and Play BIOS Ext. v1.0A");
        self.line("  Copyright (C) 1995, Award Software, Inc.");
        self.ticks(30);
        self.line("  Initializing Plug and Play Cards....");
        self.line("  PnP Init Completed");
        self.ticks(20);
        self.queue.push_back(Action::Clear);
        for (text, pause) in BIOS_TABLE {
            self.line(text);
            if pause > 0 {
                self.delay(pause);
            }
        }
        self.line("Pipelined Burst Cache SRAM");
        self.ticks(10);
        // The last key test of the POST is behind the delay above (0x1000c0851).
        self.queue.push_back(Action::Listen(None));
        self.line("Starting Windows 95...");
        self.ticks(20);
        self.queue.push_back(Action::Clear);
        self.line("Microsoft Windows 95 Startup Menu");
        self.line("─".repeat(33));
        self.line("");
        self.line("");
        self.line("  1. Windows 95");
        self.queue.push_back(Action::Color(0, 7));
        self.line("  2. DOS                    ");
        self.queue.push_back(Action::Color(7, 0));
        self.line("");
        self.write("  Choice:         Remaining:");
        self.goto(0, 23);
        self.write("F5= Safety Mode  Shift+F5=DOS-Prompt    Shift+F8=Single Step Mode [N]");
        // 0x1000c0a5d..0x1000c1038: displays 05 through 00, each for twenty
        // warp-scaled 50 ms iterations.
        self.queue.push_back(Action::BootMenu(6000));
        self.clear_row(23, "");
        // 0x1000c1129..0x1000c132e: two waits of up to 2 s which a key ends.
        self.queue.push_back(Action::BootKeyDelay(2000));
        self.queue.push_back(Action::Clear);
        self.goto(0, 2);
        self.queue.push_back(Action::BootKeyDelay(2000));
        self.line("Keyboard driver loaded.");
        self.ticks(10);
        self.line("DOSKEY installed.");
        self.ticks(10);
        self.line("");
        self.version();
    }

    /// print, mydelay(base + random(range)) and, for most lines, a one in six
    /// chance of a further stall of 200 + random(stall).
    fn boot_pause(&mut self, base: u64, range: u64, stall: Option<u64>) {
        let ms = base + self.random(range);
        self.delay(ms);
        if let Some(stall) = stall {
            if self.random(6) == 0 {
                let ms = 200 + self.random(stall);
                self.delay(ms);
            }
        }
    }

    /// debianBootSequence 0x100055690.
    pub(super) fn linux_boot(&mut self) {
        self.bios_post(10, Interrupt::LinuxPost);
        self.queue.push_back(Action::Listen(None));
        self.delay(400);
        self.queue.push_back(Action::Clear);
        self.ticks(10);
        for (y, text) in GRUB {
            self.row(y, text, 7, 0);
        }
        self.row(
            5,
            "| Debian GNU/Linux                                       |",
            15,
            1,
        );
        for n in (0..=5).rev() {
            self.clear_row(15, &format!("automatically in {n} seconds."));
            self.delay(1000);
        }
        self.queue.push_back(Action::Clear);
        self.line("Loading Linux 6.1.0-13-amd64 ...");
        self.boot_pause(20, 61, Some(301));
        self.line("Loading initial ramdisk ...");
        self.boot_pause(20, 61, None);
        self.delay(700);
        for text in KERNEL {
            self.line(text);
            if text.ends_with("Hypervisor detected: KVM") {
                self.boot_pause(20, 61, None);
                self.delay(450);
            } else {
                self.boot_pause(20, 61, Some(301));
            }
        }
        self.delay(800);
        self.line("");
        self.line("Welcome to Debian GNU/Linux 12 (bookworm)!");
        self.line("");
        self.delay(500);
        for unit in UNITS.into_iter().filter(|u| !u.is_empty()) {
            self.write("[  ");
            self.queue.push_back(Action::Color(10, 0));
            self.write("OK");
            self.queue.push_back(Action::Color(7, 0));
            self.line(format!("  ] {unit}"));
            match unit {
                "Started Journal Service." => {
                    self.boot_pause(30, 91, None);
                    self.delay(550);
                }
                "Reached target Basic System." => {
                    self.boot_pause(30, 91, None);
                    self.delay(600);
                }
                _ => self.boot_pause(30, 91, Some(251)),
            }
        }
        self.delay(700);
        self.debian_login();
    }

    /// debianLogin 0x100056290.
    fn debian_login(&mut self) {
        self.line("");
        self.line("Debian GNU/Linux 12 srv-01 tty1");
        self.line("");
        self.write("srv-01 login: ");
        // AutoMode.typeslow with typing mistakes, ending the line.
        self.type_with_errors("root");
        self.line("");
        self.write("Password: ");
        self.delay(500);
        for _ in PASSWORD.chars() {
            let ms = 60 + self.random(791);
            self.delay(ms);
            self.write("*");
        }
        self.line("");
        self.delay(400);
        for text in MOTD {
            self.line(text);
        }
        // "EEE MMM dd HH:mm:ss yyyy", local time.
        self.line(format!("Last login: {} on tty1", unix_date_string(false)));
        self.delay(300);
        self.unix_cwd = "/root".into();
    }

    fn type_with_errors(&mut self, text: &str) {
        use crate::ghost::{Ghost, Keystroke};
        let mut typer = Ghost::new(0);
        typer.type_text(text);
        for key in typer.events {
            match key {
                Keystroke::Char(c) => self.write(&c.to_string()),
                Keystroke::Backspace => self.write("\u{8}"),
                Keystroke::Wait(ms) => self.delay(ms),
            }
        }
    }

    /// cmdBootC64 0x1000522f0: C64Session.show is a scripted demonstration, after
    /// which the original leaves pixel mode and runs bootDOSOnce.
    pub(super) fn c64_return_to_dos(&mut self) {
        self.queue.push_back(Action::Boot(Mode::Dos));
    }
}
