//! Getting a machine whose database was restored from an earlier backup in
//! step with its sync service again ([`orcnotes_core::sync::restored`]).

use crate::{Client, Failure, ServiceUrl, Timeouts};
use orcnotes_core::Store;
use orcnotes_core::sync::restored::{self, Compare, Found, Own};
use orcnotes_core::sync::settings::{Connection, Files, writer_of};

fn local(error: orcnotes_core::Error) -> Failure {
    Failure::Invalid(error.message)
}

/// Shares this machine's part again when the service, which holds its
/// operations up to the `machine_seq` `held`, holds ones its database lacks,
/// or `refused` its next one as a repeat. Whether it did: never while a
/// workspace here is linked. Unless `allowed`, one it would share again for
/// is refused as the service refuses its next write.
pub fn recover(
    files: &Files,
    timeouts: Timeouts,
    held: i64,
    refused: bool,
    allowed: bool,
) -> Result<bool, Failure> {
    let Some(connection) = files.connection().map_err(local)? else {
        return Ok(false);
    };
    let mut store = Store::open(files.dir()).map_err(local)?;
    let machine = &connection.machine.id;
    if restored::links_any(store.connection()).map_err(local)?
        || !refused && !restored::is_behind(store.connection(), machine, held).map_err(local)?
    {
        return Ok(false);
    }
    if !allowed {
        return Err(Failure::Refused {
            status: 409,
            code: "SEQ_CONFLICT".to_owned(),
            message: format!(
                "it holds this machine's operations up to machine_seq {held}, which its database lacks"
            ),
            retried: false,
            details: None,
        });
    }
    let found = find(files, &store, &connection, timeouts, held, Compare::All)?;
    let service = &connection.service.id;
    restored::share_again(&mut store, service, writer_of(&connection), found).map_err(local)?;
    Ok(true)
}

/// Compares what this machine sent under its earlier identities on the
/// service with what it has, when a connect left that to do.
pub fn compare_earlier(files: &Files, timeouts: Timeouts) -> Result<(), Failure> {
    let Some(connection) = files.connection().map_err(local)? else {
        return Ok(());
    };
    let mut store = Store::open(files.dir()).map_err(local)?;
    if !restored::to_compare(store.connection()).map_err(local)? {
        return Ok(());
    }
    let found = find(files, &store, &connection, timeouts, 0, Compare::Earlier)?;
    store
        .write(|tx| restored::compared(tx, found))
        .map_err(local)
}

/// Fetches this machine's operations that its database may lack, and
/// compares them with it.
fn find(
    files: &Files,
    store: &Store,
    connection: &Connection,
    timeouts: Timeouts,
    held: i64,
    which: Compare,
) -> Result<Found, Failure> {
    let machine = &connection.machine.id;
    let service = &connection.service.id;
    let own = Own::read(store.connection(), service, machine, held, which).map_err(local)?;
    let url = ServiceUrl::parse(&connection.service.url).map_err(Failure::Invalid)?;
    let client = Client::new(&url, timeouts);
    let token = files.token().map_err(local)?.unwrap_or_default();
    let mut envelopes = Vec::new();
    let mut after = own.after;
    loop {
        let mut ops = client.catch_up(&token, after)?.ops;
        let Some(last) = ops.last().and_then(|op| op["seq"].as_i64()) else {
            break;
        };
        after = last;
        let sent = ops.iter_mut().map(|op| op["envelope"].take());
        envelopes.extend(sent.filter(|envelope| own.wrote(envelope)));
    }
    restored::compare(store.connection(), &own, &envelopes).map_err(local)
}
