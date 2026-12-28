pub use nokyma_mongodb::{MongoCapData, bson};

use super::caps::{NativeHandle, NetCapData};
use crate::runtime::vm::Value;
use std::sync::Arc;

fn borrow_net<'a>(val: Option<&'a Value>, fn_name: &str) -> Result<&'a NetCapData, String> {
    match val.and_then(Value::as_handle) {
        Some(NativeHandle::NetCap(c)) => Ok(c.as_ref()),
        _ => Err(format!("{}: se esperaba NetCap", fn_name)),
    }
}

fn borrow_mongo<'a>(val: Option<&'a Value>, fn_name: &str) -> Result<&'a MongoCapData, String> {
    match val.and_then(Value::as_handle) {
        Some(NativeHandle::MongoCap(c)) => Ok(c.as_ref()),
        _ => Err(format!("{}: se esperaba MongoCap", fn_name)),
    }
}

pub fn try_call_mongodb(func_name: &str, args: &[Value]) -> Option<Result<Value, String>> {
    match func_name {
        "mongo_connect" => Some({
            let net = match borrow_net(args.first(), "mongo_connect") {
                Ok(n) => n,
                Err(e) => return Some(Err(e)),
            };
            match (args.get(1), args.get(2)) {
                (Some(Value::String(endpoint)), Some(Value::String(database))) => {
                    if !net.allows(endpoint) {
                        return Some(Err(format!(
                            "Violación NetCap en mongo_connect: endpoint MongoDB '{}' no autorizado",
                            endpoint
                        )));
                    }
                    MongoCapData::connect_pooled(
                        endpoint.as_ref().clone(),
                        database.as_ref().clone(),
                    )
                    .map(|cap| Value::handle(NativeHandle::MongoCap(Arc::new(cap))))
                }
                _ => Err("mongo_connect espera (NetCap, String, String)".into()),
            }
        }),
        "mongo_upsert_doc" => Some({
            let mongo = match borrow_mongo(args.first(), "mongo_upsert_doc") {
                Ok(m) => m,
                Err(e) => return Some(Err(e)),
            };
            match (args.get(1), args.get(2), args.get(3)) {
                (
                    Some(Value::String(collection)),
                    Some(Value::String(id)),
                    Some(Value::String(doc_json)),
                ) => mongo.upsert_doc(collection, id, doc_json).map(Value::Bool),
                _ => Err("mongo_upsert_doc espera (MongoCap, String, String, String)".into()),
            }
        }),
        "mongo_find_one" => Some({
            let mongo = match borrow_mongo(args.first(), "mongo_find_one") {
                Ok(m) => m,
                Err(e) => return Some(Err(e)),
            };
            match (args.get(1), args.get(2)) {
                (Some(Value::String(collection)), Some(Value::String(id))) => mongo
                    .find_one_canonical(collection, id)
                    .map(Value::from_string),
                _ => Err("mongo_find_one espera (MongoCap, String, String)".into()),
            }
        }),
        "mongo_find_all" => Some({
            let mongo = match borrow_mongo(args.first(), "mongo_find_all") {
                Ok(m) => m,
                Err(e) => return Some(Err(e)),
            };
            match (args.get(1), args.get(2)) {
                (Some(Value::String(collection)), Some(Value::String(filter_json))) => mongo
                    .find_all_canonical(collection, filter_json)
                    .map(Value::from_string),
                _ => Err("mongo_find_all espera (MongoCap, String, String)".into()),
            }
        }),
        "mongo_delete_one" => Some({
            let mongo = match borrow_mongo(args.first(), "mongo_delete_one") {
                Ok(m) => m,
                Err(e) => return Some(Err(e)),
            };
            match (args.get(1), args.get(2)) {
                (Some(Value::String(collection)), Some(Value::String(id))) => {
                    mongo.delete_one(collection, id).map(Value::Bool)
                }
                _ => Err("mongo_delete_one espera (MongoCap, String, String)".into()),
            }
        }),
        "mongo_connect_try" => Some({
            use super::failure::{DriverFailure, ErrorKind, into_result_value};
            let res = (|| {
                let net = borrow_net(args.first(), "mongo_connect_try").map_err(|e| {
                    DriverFailure::new(ErrorKind::InvalidInput, "mongo_connect_try", e)
                })?;
                match (args.get(1), args.get(2)) {
                    (Some(Value::String(endpoint)), Some(Value::String(database))) => {
                        if !net.allows(endpoint) {
                            return Err(DriverFailure::new(
                                ErrorKind::PermissionDenied,
                                "mongo_connect_try",
                                format!("endpoint '{}' not in NetCap allowlist", endpoint),
                            ));
                        }
                        MongoCapData::connect_pooled_typed(
                            endpoint.as_ref().clone(),
                            database.as_ref().clone(),
                        )
                        .map(|cap| Value::handle(NativeHandle::MongoCap(Arc::new(cap))))
                        .map_err(|e| DriverFailure::from_driver_error("mongo_connect_try", &e))
                    }
                    _ => Err(DriverFailure::new(
                        ErrorKind::InvalidInput,
                        "mongo_connect_try",
                        "expects (NetCap, String, String)",
                    )),
                }
            })();
            Ok(into_result_value(res))
        }),
        "mongo_upsert_doc_try" => Some({
            use super::failure::{DriverFailure, ErrorKind, into_result_value};
            let res = (|| {
                let mongo = borrow_mongo(args.first(), "mongo_upsert_doc_try").map_err(|e| {
                    DriverFailure::new(ErrorKind::InvalidInput, "mongo_upsert_doc_try", e)
                })?;
                match (args.get(1), args.get(2), args.get(3)) {
                    (
                        Some(Value::String(collection)),
                        Some(Value::String(id)),
                        Some(Value::String(doc_json)),
                    ) => mongo
                        .upsert_doc_typed(collection, id, doc_json)
                        .map(Value::Bool)
                        .map_err(|e| DriverFailure::from_driver_error("mongo_upsert_doc_try", &e)),
                    _ => Err(DriverFailure::new(
                        ErrorKind::InvalidInput,
                        "mongo_upsert_doc_try",
                        "expects (MongoCap, String, String, String)",
                    )),
                }
            })();
            Ok(into_result_value(res))
        }),
        "mongo_find_one_try" => Some({
            use super::failure::{
                DriverFailure, ErrorKind, into_result_value, option_none, option_some,
            };
            let res = (|| {
                let mongo = borrow_mongo(args.first(), "mongo_find_one_try").map_err(|e| {
                    DriverFailure::new(ErrorKind::InvalidInput, "mongo_find_one_try", e)
                })?;
                match (args.get(1), args.get(2)) {
                    (Some(Value::String(collection)), Some(Value::String(id))) => mongo
                        .find_one_option_typed(collection, id)
                        .map(|opt| match opt {
                            Some(s) => option_some(Value::from_string(s)),
                            None => option_none(),
                        })
                        .map_err(|e| DriverFailure::from_driver_error("mongo_find_one_try", &e)),
                    _ => Err(DriverFailure::new(
                        ErrorKind::InvalidInput,
                        "mongo_find_one_try",
                        "expects (MongoCap, String, String)",
                    )),
                }
            })();
            Ok(into_result_value(res))
        }),
        "mongo_find_all_try" => Some({
            use super::failure::{DriverFailure, ErrorKind, into_result_value};
            let res = (|| {
                let mongo = borrow_mongo(args.first(), "mongo_find_all_try").map_err(|e| {
                    DriverFailure::new(ErrorKind::InvalidInput, "mongo_find_all_try", e)
                })?;
                match (args.get(1), args.get(2)) {
                    (Some(Value::String(collection)), Some(Value::String(filter_json))) => mongo
                        .find_all_canonical_typed(collection, filter_json)
                        .map(Value::from_string)
                        .map_err(|e| DriverFailure::from_driver_error("mongo_find_all_try", &e)),
                    _ => Err(DriverFailure::new(
                        ErrorKind::InvalidInput,
                        "mongo_find_all_try",
                        "expects (MongoCap, String, String)",
                    )),
                }
            })();
            Ok(into_result_value(res))
        }),
        "mongo_delete_one_try" => Some({
            use super::failure::{DriverFailure, ErrorKind, into_result_value};
            let res = (|| {
                let mongo = borrow_mongo(args.first(), "mongo_delete_one_try").map_err(|e| {
                    DriverFailure::new(ErrorKind::InvalidInput, "mongo_delete_one_try", e)
                })?;
                match (args.get(1), args.get(2)) {
                    (Some(Value::String(collection)), Some(Value::String(id))) => mongo
                        .delete_one_typed(collection, id)
                        .map(Value::Bool)
                        .map_err(|e| DriverFailure::from_driver_error("mongo_delete_one_try", &e)),
                    _ => Err(DriverFailure::new(
                        ErrorKind::InvalidInput,
                        "mongo_delete_one_try",
                        "expects (MongoCap, String, String)",
                    )),
                }
            })();
            Ok(into_result_value(res))
        }),
        _ => None,
    }
}
