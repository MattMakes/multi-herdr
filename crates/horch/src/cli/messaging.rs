use std::process::ExitCode;

use anyhow::Result;
use clap::Subcommand;

use super::{done, joined, Ctx};
use crate::cmd;

#[derive(Subcommand)]
pub(crate) enum MessagingCommand {
    /// Send a message into another pane's terminal.
    Tell {
        /// Registered role to deliver to, e.g. orchestrator or sonnet-1.
        role: String,
        /// Orchestrator only: answer the open question with this id (the #<id> of its line). It closes that question only; a tell without it closes none.
        #[arg(long, value_name = "ID")]
        answers: Option<String>,
        /// The message. Joined with spaces.
        #[arg(required = true, trailing_var_arg = true)]
        message: Vec<String>,
    },

    /// List the roles registered in this workspace. The orchestrator also gets its pending mail, printed last and acknowledged; workers get only the role list.
    Inbox {
        /// Print only the role list; leave mail pending.
        #[arg(long, conflicts_with = "peek")]
        roles: bool,
        /// Orchestrator only: print pending mail without acknowledging it. Workers get only the role list.
        #[arg(long)]
        peek: bool,
    },

    /// Print a truncated message in full, in a pane with horch_access: report.
    Message {
        /// The file that the truncated message names.
        file: std::path::PathBuf,
    },

    /// Read the last lines of a registered role's pane without typing.
    Peek {
        role: String,
        #[arg(long, default_value_t = 20)]
        lines: usize,
    },

    /// Append a progress note to this worker's own ledger record.
    Note {
        /// Share a project fact with workers launched after this command.
        #[arg(long)]
        fact: bool,
        #[arg(required = true, trailing_var_arg = true)]
        text: Vec<String>,
    },
}

impl MessagingCommand {
    pub(crate) fn dispatch(self, ctx: &mut Ctx) -> Result<ExitCode> {
        match self {
            MessagingCommand::Tell {
                role,
                answers,
                message,
            } => done(match answers {
                Some(id) => cmd::messaging::tell_answer(ctx, &role, &id, &joined(&message)),
                None => cmd::messaging::tell(ctx, &role, &joined(&message)),
            }),
            MessagingCommand::Inbox { roles, peek } => {
                done(cmd::messaging::inbox(ctx, roles, peek))
            }
            MessagingCommand::Message { file } => done(Err(anyhow::anyhow!(
                "horch message works only in a pane with horch_access: report; read {}",
                file.display()
            ))),
            MessagingCommand::Peek { role, lines } => done(cmd::messaging::peek(ctx, &role, lines)),
            MessagingCommand::Note { text, fact } => note_command(ctx, &joined(&text), fact),
        }
    }
}

fn note_command(ctx: &mut Ctx, text: &str, fact: bool) -> Result<ExitCode> {
    if !fact {
        return cmd::messaging::note(ctx, text);
    }
    cmd::messaging::note_fact(ctx, text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Cli, Command};
    use clap::Parser;

    #[test]
    fn tell_joins_its_trailing_words() {
        let cli = Cli::try_parse_from(["horch", "tell", "sonnet-1", "fix", "the", "bug"]).unwrap();
        match cli.command {
            Command::Messaging(MessagingCommand::Tell {
                role,
                answers,
                message,
            }) => {
                assert_eq!(role, "sonnet-1");
                assert_eq!(answers, None);
                assert_eq!(joined(&message), "fix the bug");
            }
            _ => panic!("wrong subcommand"),
        }
    }

    #[test]
    fn trf_25_tell_takes_the_question_id_to_answer() {
        let cli = Cli::try_parse_from([
            "horch",
            "tell",
            "opus-1",
            "--answers",
            "0a1b2c3d",
            "Use",
            "A",
        ])
        .unwrap();
        match cli.command {
            Command::Messaging(MessagingCommand::Tell {
                role,
                answers,
                message,
            }) => {
                assert_eq!(role, "opus-1");
                assert_eq!(answers.as_deref(), Some("0a1b2c3d"));
                assert_eq!(joined(&message), "Use A");
            }
            _ => panic!("wrong subcommand"),
        }
    }

    #[test]
    fn tell_preserves_a_single_quoted_message() {
        let cli = Cli::try_parse_from(["horch", "tell", "orchestrator", "[a] DONE: x, y"]).unwrap();
        match cli.command {
            Command::Messaging(MessagingCommand::Tell { message, .. }) => {
                assert_eq!(joined(&message), "[a] DONE: x, y")
            }
            _ => panic!("wrong subcommand"),
        }
    }

    #[test]
    fn tell_requires_a_message() {
        assert!(Cli::try_parse_from(["horch", "tell", "sonnet-1"]).is_err());
    }
}
