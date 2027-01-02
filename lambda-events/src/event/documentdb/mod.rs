pub mod events;

use self::events::{
    delete_event::ChangeDeleteEvent, drop_database_event::ChangeDropDatabaseEvent, drop_event::ChangeDropEvent,
    insert_event::ChangeInsertEvent, invalidate_event::ChangeInvalidateEvent, rename_event::ChangeRenameEvent,
    replace_event::ChangeReplaceEvent, update_event::ChangeUpdateEvent,
};
#[cfg(feature = "builders")]
use bon::Builder;
use serde::{Deserialize, Serialize};
#[cfg(feature = "catch-all-fields")]
use serde_json::Value;

#[non_exhaustive]
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "operationType", rename_all = "camelCase")]
pub enum ChangeEvent {
    Insert(ChangeInsertEvent),
    Delete(ChangeDeleteEvent),
    Drop(ChangeDropEvent),
    DropDatabase(ChangeDropDatabaseEvent),
    Invalidate(ChangeInvalidateEvent),
    Replace(ChangeReplaceEvent),
    Update(ChangeUpdateEvent),
    Rename(ChangeRenameEvent),
}

#[non_exhaustive]
#[cfg_attr(feature = "builders", derive(Builder))]
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct DocumentDbInnerEvent {
    pub event: ChangeEvent,
    /// Catchall to catch any additional fields that were present but not explicitly defined by this struct.
    /// Enabled with Cargo feature `catch-all-fields`.
    /// If `catch-all-fields` is disabled, any additional fields that are present will be ignored.
    #[cfg(feature = "catch-all-fields")]
    #[cfg_attr(docsrs, doc(cfg(feature = "catch-all-fields")))]
    #[serde(flatten)]
    #[cfg_attr(feature = "builders", builder(default))]
    pub other: serde_json::Map<String, Value>,
}

#[non_exhaustive]
#[cfg_attr(feature = "builders", derive(Builder))]
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentDbEvent {
    #[serde(default)]
    pub event_source_arn: Option<String>,
    pub events: Vec<DocumentDbInnerEvent>,
    #[serde(default)]
    pub event_source: Option<String>,
    /// Catchall to catch any additional fields that were present but not explicitly defined by this struct.
    /// Enabled with Cargo feature `catch-all-fields`.
    /// If `catch-all-fields` is disabled, any additional fields that are present will be ignored.
    #[cfg(feature = "catch-all-fields")]
    #[cfg_attr(docsrs, doc(cfg(feature = "catch-all-fields")))]
    #[serde(flatten)]
    #[cfg_attr(feature = "builders", builder(default))]
    pub other: serde_json::Map<String, Value>,
}

#[cfg(test)]
#[cfg(feature = "documentdb")]
mod test {
    use super::*;

    pub type Event = DocumentDbEvent;

    fn test_example(data: &[u8]) {
        let parsed: Event = serde_json::from_slice(data).unwrap();
        let output: String = serde_json::to_string(&parsed).unwrap();
        let reparsed: Event = serde_json::from_slice(output.as_bytes()).unwrap();

        assert_eq!(parsed, reparsed);
    }

    #[test]
    fn example_documentdb_insert_event() {
        test_example(include_bytes!("../../fixtures/example-documentdb-insert-event.json"));
    }

    #[test]
    fn example_documentdb_delete_event() {
        test_example(include_bytes!("../../fixtures/example-documentdb-delete-event.json"));
    }

    #[test]
    fn example_documentdb_drop_event() {
        test_example(include_bytes!("../../fixtures/example-documentdb-drop-event.json"));
    }

    #[test]
    fn example_documentdb_replace_event() {
        test_example(include_bytes!("../../fixtures/example-documentdb-replace-event.json"));
    }

    #[test]
    fn example_documentdb_update_event() {
        test_example(include_bytes!("../../fixtures/example-documentdb-update-event.json"));
    }

    #[test]
    fn example_documentdb_rename_event() {
        test_example(include_bytes!("../../fixtures/example-documentdb-rename-event.json"));
    }

    #[test]
    fn example_documentdb_invalidate_event() {
        test_example(include_bytes!(
            "../../fixtures/example-documentdb-invalidate-event.json"
        ));
    }

    #[test]
    fn example_documentdb_drop_database_event() {
        test_example(include_bytes!(
            "../../fixtures/example-documentdb-drop-database-event.json"
        ));
    }

    fn change_event(operation: &str, extra: serde_json::Value) -> ChangeEvent {
        let mut event = serde_json::json!({
            "_id": { "_data": "0163eeb6e7000000090100000009000041e1" },
            "clusterTime": { "$timestamp": { "t": 1676588775, "i": 9 } },
            "documentKey": { "_id": { "$oid": "63eeb6e7d418cd98afb1c1d7" } },
            "ns": { "db": "test_database", "coll": "test_collection" },
            "operationType": operation,
        });
        event
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());

        let data = serde_json::json!({ "eventSource": "aws:docdb", "events": [{ "event": event }] });
        let mut parsed: Event = serde_json::from_value(data).unwrap();
        let output = serde_json::to_value(&parsed).unwrap();
        assert_eq!(parsed, serde_json::from_value(output).unwrap());
        parsed.events.remove(0).event
    }

    #[test]
    fn documentdb_insert_event_exposes_document() {
        let event = change_event(
            "insert",
            serde_json::json!({
                "fullDocument": { "_id": { "$oid": "63eeb6e7d418cd98afb1c1d7" }, "anyField": "sampleValue" }
            }),
        );
        let ChangeEvent::Insert(insert) = event else {
            panic!("expected an insert event, got {event:?}");
        };

        assert_eq!(insert.ns.db, "test_database");
        assert_eq!(insert.ns.coll.as_deref(), Some("test_collection"));
        assert_eq!(insert.document_key.id.oid, "63eeb6e7d418cd98afb1c1d7");
        assert_eq!(insert.cluster_time.unwrap().timestamp.t, 1676588775);
        assert_eq!(insert.full_document.unwrap()["anyField"], "sampleValue");
    }

    #[test]
    fn documentdb_replace_event_exposes_document() {
        let event = change_event("replace", serde_json::json!({ "fullDocument": { "x": 2 } }));
        let ChangeEvent::Replace(replace) = event else {
            panic!("expected a replace event, got {event:?}");
        };

        assert_eq!(replace.full_document.unwrap()["x"], 2);
    }

    #[test]
    fn documentdb_update_event_without_truncated_arrays() {
        // Shape of the update samples in the Amazon DocumentDB developer guide
        let event = change_event(
            "update",
            serde_json::json!({ "updateDescription": { "removedFields": [], "updatedFields": { "x": 2 } } }),
        );
        let ChangeEvent::Update(update) = event else {
            panic!("expected an update event, got {event:?}");
        };

        assert_eq!(update.full_document, None);
        assert_eq!(update.update_description.updated_fields["x"], 2);
        assert!(update.update_description.removed_fields.is_empty());
        assert!(update.update_description.truncated_arrays.is_empty());
    }

    #[test]
    fn documentdb_update_event_with_update_lookup() {
        let event = change_event(
            "update",
            serde_json::json!({
                "fullDocument": { "x": 2, "y": [1] },
                "updateDescription": {
                    "removedFields": ["z"],
                    "truncatedArrays": [{ "field": "y", "newSize": 1 }],
                    "updatedFields": { "x": 2 }
                }
            }),
        );
        let ChangeEvent::Update(update) = event else {
            panic!("expected an update event, got {event:?}");
        };

        assert_eq!(update.full_document.unwrap()["y"], serde_json::json!([1]));
        assert_eq!(update.update_description.removed_fields, ["z"]);
        assert_eq!(update.update_description.truncated_arrays[0].field, "y");
        assert_eq!(update.update_description.truncated_arrays[0].new_size, 1);
    }
}
