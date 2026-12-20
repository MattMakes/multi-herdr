use std::collections::BTreeMap;

use horch_core::runtime::RuntimeContext;

use super::Reply;

pub fn serve(_runtime: &RuntimeContext, slug: &str, _query: &BTreeMap<String, String>) -> Reply {
    Reply::error(
        404,
        &format!("the run board file viewer is not built yet for run `{slug}`"),
    )
}
