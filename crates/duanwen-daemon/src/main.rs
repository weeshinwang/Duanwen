use duanwen_core::platform::FallbackPlatformWorker;
use duanwen_daemon::DaemonServer;
use std::io;

fn main() {
    let server = DaemonServer::new(FallbackPlatformWorker);
    let stdin = io::stdin();
    let stdout = io::stdout();
    if let Err(err) = server.serve_ndjson(stdin.lock(), stdout.lock()) {
        eprintln!("duanwen-daemon 退出异常：{err}");
        std::process::exit(1);
    }
}
