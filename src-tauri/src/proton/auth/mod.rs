pub mod app_credential_provider;
pub mod app_event_handler;
pub mod context;

use pass::PassClient;
use pass::auth::TokioContext;

pub type QuarkPassClient = PassClient<TokioContext>;
