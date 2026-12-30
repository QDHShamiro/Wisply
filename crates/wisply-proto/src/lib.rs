mod handoff;
mod home;
mod l2;
mod limits;
mod link;
mod listen;
mod pipe;
mod skew;
mod words;

pub use handoff::{HANDOFF, handoff, handoff_line};
pub use home::{
    BY_PROGRAM, address, by_program, default_home, home, home_var, is_default_home, key_token, make_key, old_home,
    pin_home, random_token, same_token, user, user_dir,
};
pub use l2::{Incoming, Reply, Request};
pub use limits::hook_limit;
pub use link::Link;
pub use listen::Listener;
pub use pipe::{Conn, exchange_once};
pub use skew::older_daemon;
pub use words::{own, steps, words};

pub const WINDOW_SID: &str = "wisply-ui";
/// Set for every program a script (code mode) starts.
pub const IN_SCRIPT: &str = "WISPLY_CODEMODE";
