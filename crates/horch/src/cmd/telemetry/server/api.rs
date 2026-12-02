use std::sync::Arc;

use super::{Ctx, Reply};

pub fn get(_ctx: &Arc<Ctx>, _route: &str, _query: &str) -> Reply {
    Reply::not_found()
}
