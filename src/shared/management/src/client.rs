//! The side of the tool.

use std::time::Duration;

use hyunasf_protocol::management::{ManagementRequest, ManagementResponse};
use thiserror::Error;
use tokio::net::{TcpStream, ToSocketAddrs};
use tokio::time::timeout;

use crate::session::{ManagementKey, Operator, Session, SessionError, greet_server};

/// How long the greeting may take.
const CONNECT_PATIENCE: Duration = Duration::from_secs(5);
/// How long an answer may take; the server gives up on a game core long before.
const ANSWER_PATIENCE: Duration = Duration::from_secs(30);

#[derive(Debug, Error)]
pub enum ClientError {
    #[error("the server does not answer")]
    NoAnswer,
    #[error(transparent)]
    Session(#[from] SessionError),
}

/// A connection to the management channel of a running server. After an error it is of no use any more: connect again.
pub struct ManagementClient {
    session: Session<TcpStream>,
}

impl ManagementClient {
    pub async fn connect(address: impl ToSocketAddrs, key: &ManagementKey, operator: &Operator) -> Result<Self, ClientError> {
        let greeted = async {
            let stream = TcpStream::connect(address).await.map_err(SessionError::from)?;
            stream.set_nodelay(true).map_err(SessionError::from)?;
            greet_server(stream, key, operator).await
        };
        let session = timeout(CONNECT_PATIENCE, greeted).await.map_err(|_| ClientError::NoAnswer)??;
        Ok(Self { session })
    }

    /// Asks for one thing and waits for the answer. A refusal of the server is an answer
    /// ([`ManagementResponse::Failed`]), not an error.
    pub async fn request(&mut self, request: &ManagementRequest) -> Result<ManagementResponse, ClientError> {
        let answered = async {
            self.session.send(request).await?;
            self.session.receive().await?.ok_or(SessionError::Closed)
        };
        Ok(timeout(ANSWER_PATIENCE, answered).await.map_err(|_| ClientError::NoAnswer)??)
    }
}
