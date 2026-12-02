use std::sync::Arc;

use super::{Ctx, Reply};

pub fn quota_override(_ctx: &Arc<Ctx>, _body: &[u8]) -> Reply {
    Reply::not_found()
}

pub fn refresh(_ctx: &Arc<Ctx>, _body: &[u8]) -> Reply {
    Reply::not_found()
}
