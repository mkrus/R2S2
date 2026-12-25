//! The sign-ins run on a thread of their own, so that a sync cannot delay them.

use std::sync::Arc;

use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use super::api::{FreshRssApi, FreshRssError};

/// Commands the UI sends to the account thread.
/// It has no `Debug`, so the password cannot reach a log.
pub enum AccountCommand {
    /// Sign in. It ends a sign-in that still runs.
    SignIn {
        /// The result carries it back, so that the UI can tell a late one.
        generation: u64,
        /// A `web_address`.
        server_url: String,
        username: String,
        password: String,
    },
    /// Stop the sign-in that runs.
    Cancel,
}

/// The end of a sign-in: the token, or why there is none.
pub struct SignInResult {
    pub generation: u64,
    pub result: Result<String, FreshRssError>,
}

/// Spawn the account thread.
/// It stops when the command channel closes.
pub fn spawn_account_thread<A: FreshRssApi>(
    api: Arc<A>,
    rx_cmd: mpsc::UnboundedReceiver<AccountCommand>,
) -> mpsc::UnboundedReceiver<SignInResult> {
    let (tx_result, rx_result) = mpsc::unbounded_channel();
    std::thread::spawn(move || {
        let Ok(rt) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .inspect_err(|e| log::error!("account: failed to build tokio runtime: {e}"))
        else {
            return;
        };
        rt.block_on(run_account(api, rx_cmd, tx_result));
    });
    rx_result
}

async fn run_account<A: FreshRssApi>(
    api: Arc<A>,
    mut rx_cmd: mpsc::UnboundedReceiver<AccountCommand>,
    tx_result: mpsc::UnboundedSender<SignInResult>,
) {
    let mut running: Option<JoinHandle<()>> = None;
    loop {
        let command = rx_cmd.recv().await;
        if let Some(task) = running.take() {
            task.abort();
        }
        match command {
            Some(AccountCommand::SignIn { generation, server_url, username, password }) => {
                let api = api.clone();
                let tx_result = tx_result.clone();
                running = Some(tokio::spawn(async move {
                    let result = api.sign_in(&server_url, &username, &password).await;
                    let _ = tx_result.send(SignInResult { generation, result });
                }));
            }
            Some(AccountCommand::Cancel) => {}
            None => break,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use super::*;
    use crate::freshrss::api::{IdList, Mark, ServerFeed, ServerItem};
    use crate::model::FreshRssAccount;

    /// Answers after 10 seconds with the user name as the token, and counts the sign-ins that were dropped.
    #[derive(Default)]
    struct SlowApi {
        dropped: AtomicUsize,
    }

    struct CountDrop<'a>(&'a AtomicUsize, bool);

    impl Drop for CountDrop<'_> {
        fn drop(&mut self) {
            if !self.1 {
                self.0.fetch_add(1, Ordering::SeqCst);
            }
        }
    }

    impl FreshRssApi for SlowApi {
        async fn sign_in(&self, _: &str, username: &str, _: &str) -> Result<String, FreshRssError> {
            let mut guard = CountDrop(&self.dropped, false);
            tokio::time::sleep(Duration::from_secs(10)).await;
            guard.1 = true;
            Ok(username.to_string())
        }

        async fn edit_token(&self, _: &FreshRssAccount) -> Result<String, FreshRssError> {
            unreachable!("a sign-in does not sync")
        }

        async fn feeds(&self, _: &FreshRssAccount) -> Result<Vec<ServerFeed>, FreshRssError> {
            unreachable!("a sign-in does not sync")
        }

        async fn item_ids(&self, _: &FreshRssAccount, _: IdList, _: Option<&str>) -> Result<Vec<i64>, FreshRssError> {
            unreachable!("a sign-in does not sync")
        }

        async fn items(&self, _: &FreshRssAccount, _: &[i64]) -> Result<Vec<ServerItem>, FreshRssError> {
            unreachable!("a sign-in does not sync")
        }

        async fn edit_tag(&self, _: &FreshRssAccount, _: &str, _: &[i64], _: Mark) -> Result<(), FreshRssError> {
            unreachable!("a sign-in does not sync")
        }
    }

    fn sign_in(generation: u64, username: &str) -> AccountCommand {
        AccountCommand::SignIn {
            generation,
            server_url: "https://rss.example.com".into(),
            username: username.into(),
            password: "p".into(),
        }
    }

    /// Sends each command a second after the one before, and returns the results and the dropped sign-ins.
    async fn results_of(commands: Vec<AccountCommand>) -> (Vec<(u64, String)>, usize) {
        let api = Arc::new(SlowApi::default());
        let (tx_cmd, rx_cmd) = mpsc::unbounded_channel();
        let (tx_result, mut rx_result) = mpsc::unbounded_channel();
        let run = run_account(api.clone(), rx_cmd, tx_result);
        let drive = async move {
            for command in commands {
                tx_cmd.send(command).ok();
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
            tokio::time::sleep(Duration::from_secs(60)).await;
        };
        tokio::join!(run, drive);
        let mut results = Vec::new();
        while let Ok(done) = rx_result.try_recv() {
            results.push((done.generation, done.result.unwrap()));
        }
        (results, api.dropped.load(Ordering::SeqCst))
    }

    #[tokio::test(start_paused = true)]
    async fn a_sign_in_ends_with_its_generation() {
        assert_eq!(results_of(vec![sign_in(3, "a")]).await, (vec![(3, "a".to_string())], 0));
    }

    #[tokio::test(start_paused = true)]
    async fn cancel_drops_the_sign_in_and_gives_no_result() {
        assert_eq!(results_of(vec![sign_in(1, "a"), AccountCommand::Cancel]).await, (vec![], 1));
    }

    #[tokio::test(start_paused = true)]
    async fn a_new_sign_in_ends_the_one_that_runs() {
        assert_eq!(results_of(vec![sign_in(1, "a"), sign_in(2, "b")]).await, (vec![(2, "b".to_string())], 1));
    }
}
