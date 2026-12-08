pub use nokyma_mongodb::{MongoCapData, bson};

use super::caps::{NativeHandle, NetCapData};
use crate::runtime::vm::Value;
use std::sync::Arc;

fn borrow_net<'a>(val: Option<&'a Value>, fn_name: &str) -> Result<&'a NetCapData, String> {
    match val {
        Some(Value::Handle(NativeHandle::NetCap(c))) => Ok(c.as_ref()),
        _ => Err(format!("{}: se esperaba NetCap", fn_name)),
    }
}

fn borrow_mongo<'a>(val: Option<&'a Value>, fn_name: &str) -> Result<&'a MongoCapData, String> {
    match val {
        Some(Value::Handle(NativeHandle::MongoCap(c))) => Ok(c.as_ref()),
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
                    MongoCapData::connect_pooled(endpoint.clone(), database.clone())
                        .map(|cap| Value::Handle(NativeHandle::MongoCap(Arc::new(cap))))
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
                (Some(Value::String(collection)), Some(Value::String(id))) => {
                    mongo.find_one_canonical(collection, id).map(Value::String)
                }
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
                    .map(Value::String),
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
        _ => None,
    }
}
