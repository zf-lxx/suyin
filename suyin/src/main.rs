use std::io::{self, Write};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use suyin::{run, RunOpts};

#[derive(Parser)]
#[command(name = "suyin", version, about = "并发、插件式的市场异动采集")]
struct Cli {
    #[command(subcommand)]
    cmd: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// 拉取全部插件，核对涨跌前提，写出归因 JSON
    Collect {
        #[arg(long, default_value = "suyin/sources.toml")]
        config: String,
        #[arg(long, default_value = "")]
        query: String,
        #[arg(long, default_value = "suyin/data/ledger.jsonl")]
        ledger: String,
        /// `-` 表示写到标准输出
        #[arg(long, default_value = "-")]
        out: String,
    },
    /// 列出可以接入的插件类型
    Plugins,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.cmd {
        Commands::Plugins => {
            println!("插件类型（在 sources.toml 里加一节 [[source]] 即可，不用改引擎）：");
            for kind in suyin::plugins::kinds() {
                println!("  {kind}");
            }
            println!("exec 插件从标准输出读 JSON 数组：title, url, summary, published, publisher。");
            println!("问句会额外临时挂上中英 Google News，不写进配置。");
            ExitCode::SUCCESS
        }
        Commands::Collect {
            config,
            query,
            ledger,
            out,
        } => {
            let runtime = match tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime,
                Err(err) => {
                    eprintln!("运行时启动失败: {err}");
                    return ExitCode::from(1);
                }
            };
            let outcome = runtime.block_on(run(RunOpts {
                config_path: config,
                query,
                ledger_path: ledger,
            }));
            match outcome {
                Ok(report) => {
                    let body = match serde_json::to_string(&report) {
                        Ok(body) => body,
                        Err(err) => {
                            eprintln!("输出失败: {err}");
                            return ExitCode::from(1);
                        }
                    };
                    if out == "-" {
                        let mut stdout = io::stdout().lock();
                        if writeln!(stdout, "{body}").is_err() {
                            return ExitCode::from(1);
                        }
                    } else if let Err(err) = std::fs::write(&out, body) {
                        eprintln!("写入 {out} 失败: {err}");
                        return ExitCode::from(1);
                    }
                    eprintln!(
                        "suyin: {} 个插件，{} 条标题，{} 个报价，沉淀 +{} / {}，{} ms",
                        report.engine.sources,
                        report.items.len(),
                        report.quotes.len(),
                        report.ledger.added,
                        report.ledger.total,
                        report.engine.elapsed_ms
                    );
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("{err}");
                    ExitCode::from(1)
                }
            }
        }
    }
}
