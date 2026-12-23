use duanwen_core::platform::FallbackPlatformWorker;
use duanwen_daemon::worker::SubprocessPlatformWorker;
use duanwen_daemon::DaemonServer;
use std::io;

fn main() {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let res = if let Some(worker) = SubprocessPlatformWorker::resolve_default() {
        let server = DaemonServer::new(worker);
        server.serve_ndjson(stdin.lock(), stdout.lock())
    } else {
        let server = DaemonServer::new(FallbackPlatformWorker);
        server.serve_ndjson(stdin.lock(), stdout.lock())
    };
    if let Err(err) = res {
        eprintln!("duanwen-daemon 退出异常：{err}");
        std::process::exit(1);
    }
}
