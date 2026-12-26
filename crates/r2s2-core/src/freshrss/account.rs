//! The sign-ins and the sends before a removal run on a thread of their own, so that a sync cannot delay them.

use std::sync::Arc;

use tokio::sync::{mpsc, OnceCell};
use tokio::task::JoinHandle;

use super::api::{FreshRssApi, FreshRssError, Mark};
use crate::model::FreshRssAccount;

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
    /// Send one change of articles. It ends a send that still runs.
    SendMarks {
        /// The answer carries it back, so that the UI can tell a late one.
        generation: u64,
        account: FreshRssAccount,
        mark: Mark,
        remote_ids: Vec<i64>,
        reply: mpsc::UnboundedSender<MarksSent>,
    },
    /// Stop the send that runs.
    CancelSend,
}

/// The end of a send: whether the server took the marks.
pub struct MarksSent {
    pub generation: u64,
    pub result: Result<(), FreshRssError>,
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
    // A sign-in and a send can run at the same time, and each ends only its own kind.
    let mut signing: Option<JoinHandle<()>> = None;
    let mut sending: Option<JoinHandle<()>> = None;
    // The edit token of the send with this generation, so that each send asks for one.
    let mut edit_token: (u64, Arc<OnceCell<String>>) = Default::default();
    loop {
        match rx_cmd.recv().await {
            Some(AccountCommand::SignIn { generation, server_url, username, password }) => {
                abort(&mut signing);
                let api = api.clone();
                let tx_result = tx_result.clone();
                signing = Some(tokio::spawn(async move {
                    let result = api.sign_in(&server_url, &username, &password).await;
                    let _ = tx_result.send(SignInResult { generation, result });
                }));
            }
            Some(AccountCommand::Cancel) => abort(&mut signing),
            Some(AccountCommand::SendMarks { generation, account, mark, remote_ids, reply }) => {
                abort(&mut sending);
                if edit_token.0 != generation {
                    edit_token = (generation, Arc::default());
                }
                let api = api.clone();
                let token = edit_token.1.clone();
                sending = Some(tokio::spawn(async move {
                    let result = send(&*api, &token, &account, mark, &remote_ids).await;
                    let _ = reply.send(MarksSent { generation, result });
                }));
            }
            Some(AccountCommand::CancelSend) => abort(&mut sending),
            None => break,
        }
    }
    abort(&mut signing);
    abort(&mut sending);
}

fn abort(task: &mut Option<JoinHandle<()>>) {
    if let Some(task) = task.take() {
        task.abort();
    }
}

async fn send<A: FreshRssApi>(
    api: &A,
    token: &OnceCell<String>,
    account: &FreshRssAccount,
    mark: Mark,
    remote_ids: &[i64],
) -> Result<(), FreshRssError> {
    let token = token.get_or_try_init(|| api.edit_token(account)).await?;
    api.edit_tag(account, token, remote_ids, mark).await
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
        /// The requests for an edit token.
        tokens: AtomicUsize,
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
            self.tokens.fetch_add(1, Ordering::SeqCst);
            Ok("edit-token".to_string())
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

        /// Takes 10 seconds, and fails with another token than that of `edit_token`.
        async fn edit_tag(&self, _: &FreshRssAccount, token: &str, _: &[i64], _: Mark) -> Result<(), FreshRssError> {
            let mut guard = CountDrop(&self.dropped, false);
            tokio::time::sleep(Duration::from_secs(10)).await;
            guard.1 = true;
            (token == "edit-token").then_some(()).ok_or(FreshRssError::NotFreshRss)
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

    fn send_marks(generation: u64, reply: &mpsc::UnboundedSender<MarksSent>) -> AccountCommand {
        let account = FreshRssAccount {
            source_id: 2,
            server_url: "https://rss.example.com".into(),
            username: "u".into(),
            auth_token: "t".into(),
        };
        AccountCommand::SendMarks { generation, account, mark: Mark::Read(true), remote_ids: vec![1], reply: reply.clone() }
    }

    fn answers(replies: &mut mpsc::UnboundedReceiver<MarksSent>) -> Vec<(u64, Result<(), FreshRssError>)> {
        std::iter::from_fn(|| replies.try_recv().ok()).map(|sent| (sent.generation, sent.result)).collect()
    }

    #[tokio::test(start_paused = true)]
    async fn a_send_answers_on_its_reply_channel() {
        let (reply, mut replies) = mpsc::unbounded_channel();
        assert_eq!(results_of(vec![send_marks(4, &reply)]).await, (vec![], 0));
        assert_eq!(answers(&mut replies), [(4, Ok(()))]);
    }

    #[tokio::test(start_paused = true)]
    async fn cancel_send_drops_the_send_and_gives_no_answer() {
        let (reply, mut replies) = mpsc::unbounded_channel();
        assert_eq!(results_of(vec![send_marks(1, &reply), AccountCommand::CancelSend]).await, (vec![], 1));
        assert_eq!(answers(&mut replies), []);
    }

    #[tokio::test(start_paused = true)]
    async fn a_sign_in_and_a_send_do_not_end_each_other() {
        let (reply, mut replies) = mpsc::unbounded_channel();
        let commands = vec![send_marks(1, &reply), sign_in(2, "b"), AccountCommand::Cancel];
        assert_eq!(results_of(commands).await, (vec![], 1), "Cancel ends the sign-in only");
        assert_eq!(answers(&mut replies), [(1, Ok(()))]);

        let commands = vec![sign_in(3, "c"), send_marks(4, &reply), AccountCommand::CancelSend];
        assert_eq!(results_of(commands).await, (vec![(3, "c".to_string())], 1), "CancelSend ends the send only");
        assert_eq!(answers(&mut replies), []);
    }

    #[tokio::test(start_paused = true)]
    async fn a_new_send_ends_the_one_that_runs() {
        let (reply, mut replies) = mpsc::unbounded_channel();
        assert_eq!(results_of(vec![send_marks(1, &reply), send_marks(2, &reply)]).await, (vec![], 1));
        assert_eq!(answers(&mut replies), [(2, Ok(()))]);
    }

    #[tokio::test(start_paused = true)]
    async fn the_batches_of_one_send_share_an_edit_token() {
        let api = Arc::new(SlowApi::default());
        let (tx_cmd, rx_cmd) = mpsc::unbounded_channel();
        let (tx_result, _results) = mpsc::unbounded_channel();
        let (reply, mut replies) = mpsc::unbounded_channel();
        let run = run_account(api.clone(), rx_cmd, tx_result);
        let drive = async {
            let mut tokens = Vec::new();
            for generation in [1, 1, 2] {
                tx_cmd.send(send_marks(generation, &reply)).ok();
                tokio::time::sleep(Duration::from_secs(60)).await;
                tokens.push(api.tokens.load(Ordering::SeqCst));
            }
            drop(tx_cmd);
            tokens
        };

        let (_, tokens) = tokio::join!(run, drive);

        assert_eq!(tokens, [1, 1, 2]);
        assert_eq!(answers(&mut replies), [(1, Ok(())), (1, Ok(())), (2, Ok(()))]);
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
