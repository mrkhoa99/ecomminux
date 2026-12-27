//! Reads whose answers are kept, and given to everybody who asks the same.

use std::sync::{Arc, Mutex, PoisonError};

use serde::Serialize;
use serde::de::DeserializeOwned;

use super::page::List;
use super::{Endpoint, Kind, Method, Page, PageRequest, Reply, Request, output};
use crate::access::Access;
use crate::cache::Answer;
use crate::command::{CommandError, Database};

/// What a shared read gets. The caller is left out on purpose, because others get the same answer.
pub struct SharedRead<I> {
    pub database: Database,
    pub input: I,
    tags: Tags,
}

type Tags = Arc<Mutex<Vec<String>>>;

impl<I> SharedRead<I> {
    /// The answer is made again after a command has cleared this tag, see
    /// [`Tx::clear`](crate::command::Tx::clear). An answer that depends on nothing is an error.
    pub fn depends_on(&self, tag: impl Into<String>) {
        let mut tags = self.tags.lock().unwrap_or_else(PoisonError::into_inner);
        tags.push(tag.into());
    }
}

impl Endpoint {
    /// Like [`read`](Self::read), but public, and with answers that are kept. An answer can be one second
    /// old, so it is not for a cart, for stock, or for a price in the checkout.
    pub fn shared_read<I, O, F, W>(address: &'static str, read: F) -> Self
    where
        I: DeserializeOwned + Send + 'static,
        O: Serialize + Send,
        F: Fn(SharedRead<I>) -> W + Send + Sync + 'static,
        W: Future<Output = Result<O, CommandError>> + Send + 'static,
    {
        let read = Arc::new(read);
        let run = move |request: Request| {
            let read = Arc::clone(&read);
            async move {
                kept(request, |request, tags| async move {
                    let output = read(shared(request, tags)?).await?;
                    output::write(&output)
                })
                .await
            }
        };
        Self::new(Method::Get, address, Access::Public, Kind::Read, run)
    }

    /// Like [`list`](Self::list), but public, and with answers that are kept, see
    /// [`shared_read`](Self::shared_read).
    pub fn shared_list<I, O, F, W>(address: &'static str, read: F) -> Self
    where
        I: DeserializeOwned + Send + 'static,
        O: Serialize + Send,
        F: Fn(SharedRead<I>, PageRequest) -> W + Send + Sync + 'static,
        W: Future<Output = Result<Page<O>, CommandError>> + Send + 'static,
    {
        let read = Arc::new(read);
        let run = move |request: Request| {
            let read = Arc::clone(&read);
            async move {
                kept(request, |mut request, tags| async move {
                    let opened = List::open(address, &mut request.input);
                    let (list, page) = opened.map_err(CommandError::Invalid)?;
                    let mut page = read(shared(request, tags)?, page).await?;
                    page.next = page.next.map(|place| list.write(&place));
                    output::write(&page)
                })
                .await
            }
        };
        Self::new(Method::Get, address, Access::Public, Kind::Read, run)
    }
}

/// Gives the kept answer, or makes it. Its name is the whole address with all fields.
async fn kept<F>(
    request: Request,
    make: impl FnOnce(Request, Tags) -> F + Send,
) -> Result<Reply, CommandError>
where
    F: Future<Output = Result<Vec<u8>, CommandError>> + Send,
{
    let address = Arc::clone(&request.address);
    let name = serde_json::json!([&*address, request.input.address]).to_string();
    let database = request.database.clone();
    let body = database.cached(&name, || async {
        let tags = Tags::default();
        let body = make(request, Arc::clone(&tags)).await?;
        let tags = std::mem::take(&mut *tags.lock().unwrap_or_else(PoisonError::into_inner));
        if tags.is_empty() {
            let text = format!("{address} does not say what its answer depends on");
            return Err(CommandError::internal(text));
        }
        Ok(Answer { body, tags })
    });
    Ok(Reply {
        body: body.await?,
        repeated: false,
        shared: true,
    })
}

fn shared<I: DeserializeOwned>(
    request: Request,
    tags: Tags,
) -> Result<SharedRead<I>, CommandError> {
    Ok(SharedRead {
        input: request.input.read().map_err(CommandError::Invalid)?,
        database: request.database,
        tags,
    })
}
