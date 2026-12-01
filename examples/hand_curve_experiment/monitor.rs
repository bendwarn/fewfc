use std::io::Write;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use super::Check;

pub(super) enum Progress {
    Waiting(String),
    Applied(String),
}

pub(super) enum Update {
    Started { lane: usize, game: String },
    Progress { lane: usize, progress: Progress },
    Finished { lane: usize, result: String },
    Failed { lane: usize, error: String },
    Summary(String),
}

struct ActiveGame {
    name: String,
    waiting: String,
    last_applied: String,
    changed: Instant,
}

impl ActiveGame {
    fn line(&self, now: Instant) -> String {
        format!(
            "{} 在同一步等待 {:.1} 秒 | {} | 上一步 {}",
            self.name,
            now.duration_since(self.changed).as_secs_f64(),
            self.waiting,
            self.last_applied,
        )
    }
}

pub(super) fn observe(
    receiver: &Receiver<Update>,
    output: &mut impl Write,
    lanes: usize,
    heartbeat: Duration,
    stall: Duration,
) -> Check<()> {
    let mut games = std::iter::repeat_with(|| None::<ActiveGame>)
        .take(lanes)
        .collect::<Vec<_>>();
    let mut completed = 0;
    let mut last_heartbeat = Instant::now();
    let mut log = |line: &str| -> Check<()> {
        writeln!(output, "{line}")
            .and_then(|()| output.flush())
            .map_err(|error| error.to_string())
    };

    while completed < lanes {
        let now = Instant::now();
        let mut wait = heartbeat.saturating_sub(now.duration_since(last_heartbeat));
        for game in games.iter().flatten() {
            let elapsed = now.duration_since(game.changed);
            if elapsed >= stall {
                return Err(format!("對戰停止推進 {}", game.line(now)));
            }
            if wait.is_zero() && elapsed >= heartbeat {
                log(&format!("等待 {}", game.line(now)))?;
            }
        }
        if wait.is_zero() {
            last_heartbeat = now;
            wait = heartbeat;
        }
        for game in games.iter().flatten() {
            wait = wait.min(stall.saturating_sub(now.duration_since(game.changed)));
        }

        let update = match receiver.recv_timeout(wait) {
            Ok(update) => update,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => return Err("對戰程序中斷".into()),
        };
        match update {
            Update::Started { lane, game } => {
                log(&format!("開局 {game}"))?;
                games[lane] = Some(ActiveGame {
                    name: game,
                    waiting: "初始化對局".into(),
                    last_applied: "開局準備".into(),
                    changed: Instant::now(),
                });
            }
            Update::Progress { lane, progress } => {
                let game = games[lane].as_mut().ok_or("尚未開局")?;
                match progress {
                    Progress::Waiting(stage) => game.waiting = stage,
                    Progress::Applied(result) => {
                        log(&format!("已接受 {} | {result}", game.name))?;
                        game.waiting = "繼續推進".into();
                        game.last_applied = result;
                    }
                }
                game.changed = Instant::now();
            }
            Update::Finished { lane, result } => {
                log(&result)?;
                games[lane] = None;
            }
            Update::Failed { lane, error } => {
                return Err(games[lane].as_ref().map_or_else(
                    || error.clone(),
                    |game| format!("{} | {} | {error}", game.name, game.waiting),
                ));
            }
            Update::Summary(summary) => {
                log(&summary)?;
                completed += 1;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn timeout_identifies_the_waiting_seat_and_last_accepted_move() {
        let (send, receive) = mpsc::channel();
        send.send(Update::Started {
            lane: 0,
            game: "第 1 局".into(),
        })
        .unwrap();
        send.send(Update::Progress {
            lane: 0,
            progress: Progress::Applied("first 已出牌".into()),
        })
        .unwrap();
        send.send(Update::Progress {
            lane: 0,
            progress: Progress::Waiting("second 搜尋出牌".into()),
        })
        .unwrap();
        send.send(Update::Started {
            lane: 1,
            game: "第 2 局".into(),
        })
        .unwrap();
        let healthy = std::thread::spawn(move || {
            while send
                .send(Update::Progress {
                    lane: 1,
                    progress: Progress::Applied("仍在出牌".into()),
                })
                .is_ok()
            {
                std::thread::sleep(Duration::from_millis(10));
            }
        });
        let mut output = Vec::new();
        let failure = observe(
            &receive,
            &mut output,
            2,
            Duration::from_millis(20),
            Duration::from_millis(150),
        )
        .unwrap_err();
        drop(receive);
        healthy.join().unwrap();
        assert!(failure.contains("second 搜尋出牌"));
        assert!(failure.contains("first 已出牌"));
        let log = String::from_utf8(output).unwrap();
        assert!(log.contains("已接受 第 1 局 | first 已出牌"));
        assert!(log.contains("已接受 第 2 局 | 仍在出牌"));
        assert!(log.contains("等待 第 1 局"));
    }
}
