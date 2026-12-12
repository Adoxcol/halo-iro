use halo_iro_daemon::server;
#[tokio::main]
async fn main() {
    if std::env::args_os().any(|a| a == "--probe-gpu") {
        let mut log = vec![];
        let boards = halo_devices::msi_gpu::detect(&mut log);
        for line in log {
            println!("{line}");
        }
        println!("{} qualified GPU(s), no writes", boards.len());
        return;
    }
    for (flag, vendor) in [
        ("--test-razer", 0x1532),
        ("--test-logitech", 0x046d),
        ("--test-steelseries", 0x1038),
    ] {
        if std::env::args_os().skip(1).any(|a| a == flag) {
            if let Err(e) = halo_devices::peripherals::test(vendor) {
                eprintln!("{e}");
                std::process::exit(1)
            }
            return;
        }
    }
    if std::env::args_os().skip(1).any(|arg| arg == "--test-ram") {
        // Opt-in: fetch the official signed SMBus modules when opted in and missing.
        if halo_iro_daemon::commands::pawnio_opt_in_enabled() {
            if let Err(e) = halo_bus_pawnio::ensure_modules(true) {
                eprintln!("PawnIO SMBus modules: {e}");
            }
        }
        if let Err(e) = halo_devices::ene_ram::test_lavender() {
            eprintln!("{e}");
            std::process::exit(1)
        }
        return;
    }
    if std::env::args_os()
        .skip(1)
        .any(|arg| arg == "--test-msi-gpu")
    {
        if let Err(e) = halo_devices::msi_gpu::test_lavender() {
            eprintln!("{e}");
            std::process::exit(1)
        }
        return;
    }
    if std::env::args_os()
        .skip(1)
        .any(|arg| arg == "--restore-gpu-default")
    {
        if let Err(e) = halo_devices::msi_gpu::restore_gpu_default() {
            eprintln!("{e}");
            std::process::exit(1)
        }
        return;
    }
    if std::env::args_os()
        .skip(1)
        .any(|arg| arg == "--test-gigabyte")
    {
        if let Err(e) = halo_devices::gigabyte_ite::test_lavender() {
            eprintln!("{e}");
            std::process::exit(1)
        }
        return;
    }
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    if args.iter().any(|arg| arg == "--test-drunkdeer-wave") {
        if let Err(err) = halo_devices::drunkdeer_a75::test_wave() {
            eprintln!("{err}");
            std::process::exit(1);
        }
        return;
    }
    if args.iter().any(|arg| arg == "--test-drunkdeer") {
        if let Err(err) = halo_devices::drunkdeer_a75::test_lavender() {
            eprintln!("{err}");
            std::process::exit(1);
        }
        return;
    }
    if let Err(e) = server::run().await {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
