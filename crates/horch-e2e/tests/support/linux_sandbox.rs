#![cfg(unix)]

use horch_core::runtime::process::which;
use horch_e2e::harness::Harness;

const PROGRAMS: [&str; 2] = ["bwrap", "socat"];

#[test]
fn the_stand_ins_satisfy_the_program_search_of_the_product() {
    let h = Harness::new("sbx-search");
    h.add_linux_sandbox();

    for name in PROGRAMS {
        let found = which(Some(h.bin.as_os_str()), None, name);
        assert_eq!(found, Some(h.bin.join(name)), "{name}");
    }
}

#[test]
fn a_new_harness_has_the_stand_ins_on_linux_only() {
    let h = Harness::new("sbx-new");

    for name in PROGRAMS {
        assert_eq!(
            h.bin.join(name).exists(),
            cfg!(target_os = "linux"),
            "{name}"
        );
    }
}

#[test]
fn a_harness_without_the_sandbox_has_neither_program() {
    let h = Harness::new("sbx-none");
    h.add_linux_sandbox();
    h.remove_linux_sandbox();

    for name in PROGRAMS {
        assert_eq!(which(Some(h.bin.as_os_str()), None, name), None, "{name}");
    }
}
