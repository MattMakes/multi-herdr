use std::sync::Arc;

use tiny_http::Request;

use super::{respond, Ctx, Reply};

pub fn stream(_ctx: &Arc<Ctx>, request: Request) {
    respond(request, Reply::not_found());
}
