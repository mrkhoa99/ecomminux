//! The description of the API in the form of OpenAPI 3.1, which most tools for clients read.

use std::collections::BTreeMap;

use ecomminux_kernel::access::Access;
use ecomminux_kernel::api::{Described, Describer, Kind, Method};
use serde_json::{Map, Value, json};

use crate::Api;
use crate::file;
use crate::request::Served;

/// Which requests a description has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Audience {
    /// Only what a storefront can use.
    Public,
    /// Also everything below `/v1/admin`.
    Everybody,
}

const JSON: &str = "application/json";
const LINES: &str = "application/jsonl";

impl Api {
    /// The newest version of the API, for programs. The same shop always gives the same text.
    pub fn describe(&self, audience: Audience) -> Value {
        let version = self.newest;
        let mut paths = BTreeMap::<String, Map<String, Value>>::new();
        let mut add = |address: &str, method: Method, operation: Value| {
            let path = paths.entry(address.to_owned()).or_default();
            path.insert(word(method).to_owned(), operation);
        };
        let shown = |is_admin: bool| audience == Audience::Everybody || !is_admin;

        let mut modules = BTreeMap::<&str, (Describer, Vec<(&Served, Described)>)>::new();
        for one in self.served.iter().filter(|one| one.version == version) {
            if shown(one.endpoint.is_for_staff()) {
                let (describer, all) = modules
                    .entry(one.module)
                    .or_insert_with(|| (Describer::new(one.module), Vec::new()));
                let described = describer.endpoint(&one.endpoint);
                all.push((one, described));
            }
        }
        let mut schemas = Map::new();
        for (describer, all) in modules.into_values() {
            schemas.extend(describer.definitions());
            for (one, described) in all {
                add(
                    &one.address,
                    one.endpoint.method(),
                    operation(one, described),
                );
            }
        }
        let start = format!("/v{version}/");
        for (kind, address) in &self.kinds {
            if shown(true) && address.starts_with(&start) {
                let access = Access::Needs(kind.permission());
                add(address, Method::Post, sent_file(address, access));
            }
        }
        add(
            &format!("{start}kernel/visitors"),
            Method::Post,
            visitor(version),
        );
        let address = self.description_address();
        add(&address, Method::Get, own_description(&address));
        if self.files.is_some() {
            add(file::ADDRESS, Method::Get, read_file());
        }
        schemas.insert("Problem".to_owned(), problem());
        json!({
            "openapi": "3.1.0",
            "info": {
                "title": "ecomminux",
                "version": version.to_string(),
                "description": "Every 64-bit number, such as an ID, is text, because JavaScript rounds large numbers.",
            },
            "paths": paths,
            "components": {
                "schemas": schemas,
                "responses": {"Problem": {
                    "description": "The request was refused, or it failed",
                    "content": {"application/problem+json": {"schema": link("Problem")}},
                }},
                "securitySchemes": {
                    "key": {"type": "http", "scheme": "bearer",
                        "description": "The key of an app, or the session of a customer or of staff"},
                    "visitor": {"type": "apiKey", "in": "header", "name": "Visitor",
                        "description": "A text from POST /v1/kernel/visitors, for somebody who is not signed in"},
                },
            },
        })
    }
}

fn word(method: Method) -> &'static str {
    match method {
        Method::Get => "get",
        Method::Post => "post",
        Method::Put => "put",
        Method::Patch => "patch",
        Method::Delete => "delete",
    }
}

fn link(name: &str) -> Value {
    json!({"$ref": format!("#/components/schemas/{name}")})
}

/// Such as `get_admin_catalog_products_id`. Clients use it as the name of a function, so it never changes for an address.
fn name(method: Method, address: &str) -> String {
    // Without the version.
    let parts = address.split('/').skip(2);
    let parts = parts.map(|part| part.trim_matches(['{', '}']).replace('-', "_"));
    let parts: Vec<_> = parts.collect();
    format!("{}_{}", word(method), parts.join("_"))
}

fn answer(kind: &str, schema: &Value) -> Value {
    json!({
        "200": {"description": "Done", "content": {kind: {"schema": schema}}},
        "default": {"$ref": "#/components/responses/Problem"},
    })
}

fn header(name: &str, required: bool, schema: &Value, description: &str) -> Value {
    json!({"name": name, "in": "header", "required": required, "schema": schema, "description": description})
}

fn field(place: &str, name: &str, required: bool, schema: &Value) -> Value {
    json!({"name": name, "in": place, "required": required, "schema": schema})
}

/// A field of an address can be left out, but there is no text for `null`.
fn without_null(schema: &Value) -> Value {
    let mut schema = schema.clone();
    if let Some(Value::Array(kinds)) = schema.get_mut("type") {
        kinds.retain(|kind| kind != "null");
        if let [only] = &kinds[..] {
            schema["type"] = only.clone();
        }
    }
    if let Some(Value::Array(forms)) = schema.get_mut("anyOf") {
        forms.retain(|form| form.get("type").is_none_or(|kind| kind != "null"));
        if let [only] = &forms[..] {
            let mut only = only.clone();
            // What is said about the field is better than what is said about its type.
            if let Some(description) = schema.get("description") {
                only["description"] = description.clone();
            }
            return only;
        }
    }
    schema
}

/// Most fields inside an address are the ID of what comes before them, such as `/orders/{order}`. So nobody has to write it.
fn explained(mut schema: Value, name: &str, address: &str) -> Value {
    let is_id = schema.get("format").is_some_and(|format| format == "int64");
    if is_id && schema.get("description").is_none() {
        let before = address.split(&format!("/{{{name}}}")).next();
        let kind = before.and_then(|before| before.rsplit('/').next());
        let kind = kind.unwrap_or_default().replace('-', " ");
        schema["description"] = json!(format!("The ID of one of the {kind}"));
    }
    schema
}

fn operation(one: &Served, described: Described) -> Value {
    let endpoint = &one.endpoint;
    let (method, kind) = (endpoint.method(), endpoint.kind());
    let Described {
        mut input,
        output,
        is_list,
    } = described;
    let mut parameters = Vec::new();
    let mut fields = Map::new();
    if let Some(Value::Object(all)) = input.get_mut("properties") {
        for name in &one.fields {
            let schema = all
                .remove(*name)
                .unwrap_or_else(|| json!({"type": "string"}));
            let schema = explained(schema, name, &one.address);
            parameters.push(field("path", name, true, &schema));
        }
        fields.clone_from(all);
    } else {
        let text = json!({"type": "string"});
        let all = one
            .fields
            .iter()
            .map(|name| field("path", name, true, &text));
        parameters.extend(all);
    }
    let mut required = Vec::new();
    if let Some(Value::Array(names)) = input.get_mut("required") {
        names.retain(|name| !one.fields.iter().any(|field| name == field));
        required.clone_from(names);
    }
    let mut operation = Map::new();
    let is_public = endpoint.access() == Access::Public;
    match kind {
        Kind::Read => {
            for (name, schema) in &fields {
                let is_required = required.contains(&json!(name));
                parameters.push(field("query", name, is_required, &without_null(schema)));
            }
            if is_list {
                let limit = json!({"type": "integer", "minimum": 1, "maximum": 100, "default": 50,
                    "description": "How many at once"});
                parameters.push(field("query", "limit", false, &limit));
                let mut after = field("query", "after", false, &json!({"type": "string"}));
                after["description"] = json!("The text in `next` of the page before");
                parameters.push(after);
            }
        }
        Kind::Change | Kind::ChangeOnce(_) => {
            let body = json!({"required": true, "content": {JSON: {"schema": input}}});
            operation.insert("requestBody".to_owned(), body);
        }
        Kind::Load => {
            let description = "One input as JSON on each line";
            let body = json!({"required": true, "description": description,
                "content": {LINES: {"schema": {"type": "string"}, "x-line": input}}});
            operation.insert("requestBody".to_owned(), body);
        }
        Kind::Message => {
            let description = "In the form of the company that sends it";
            let body = json!({"description": description, "content": {"*/*": {"schema": {}}}});
            operation.insert("requestBody".to_owned(), body);
        }
    }
    if kind == Kind::Change {
        let key = json!({"type": "string", "minLength": 1, "maxLength": 255});
        let description =
            "A new one for each action, and the same one when you send that action again";
        parameters.push(header("Idempotency-Key", true, &key, description));
    }
    let responses = match kind {
        Kind::Message => answer(JSON, &json!({"type": "object", "x-personal": false})),
        Kind::Load => answer(
            LINES,
            &json!({"type": "string", "description": "One result as JSON on each line"}),
        ),
        _ => answer(JSON, &output),
    };
    let security = match kind {
        Kind::Message => json!([]),
        // A visitor who changes something must be known again.
        Kind::Change if is_public => json!([{"key": []}, {"visitor": []}]),
        _ if is_public => json!([{"key": []}, {"visitor": []}, {}]),
        _ => json!([{"key": []}]),
    };
    operation.insert("operationId".to_owned(), json!(name(method, &one.address)));
    operation.insert("summary".to_owned(), json!(endpoint.does()));
    operation.insert("tags".to_owned(), json!([one.module]));
    operation.insert("parameters".to_owned(), json!(parameters));
    operation.insert("responses".to_owned(), responses);
    operation.insert("security".to_owned(), security);
    if let Access::Needs(permission) = endpoint.access() {
        operation.insert("x-permission".to_owned(), json!(permission.name()));
        let description = format!(
            "Needs the permission `{}`: {}",
            permission.name(),
            permission.description()
        );
        operation.insert("description".to_owned(), json!(description));
    }
    if endpoint.can_dry_run() {
        // Its answer has another form, so it is not a parameter here.
        operation.insert("x-dry-run".to_owned(), json!(true));
    }
    Value::Object(operation)
}

fn sent_file(address: &str, access: Access) -> Value {
    let id = json!({"type": "string", "pattern": "^-?[0-9]+$", "format": "int64"});
    let size = json!({"type": "integer", "format": "int32"});
    let sent = json!({
        "type": "object",
        "required": ["id", "name", "type", "size"],
        "properties": {"id": id, "name": {"type": "string"}, "type": {"type": "string"}, "size": id,
            "width": size, "height": size},
    });
    let bytes = json!({"schema": {"type": "string", "format": "binary"}});
    let kind = address.rsplit('/').next().unwrap_or_default();
    let permission = match access {
        Access::Needs(permission) => json!(permission.name()),
        Access::Public => Value::Null,
    };
    json!({
        "operationId": name(Method::Post, address),
        "summary": format!("Sends a file of the kind `{kind}`, so that a change can use it by its ID"),
        "tags": ["files"],
        "parameters": [header("File-Name", true, &json!({"type": "string"}), "The name with percent-encoding")],
        "requestBody": {"required": true, "content": {"application/octet-stream": bytes}},
        "responses": answer(JSON, &sent),
        "security": [{"key": []}],
        "x-permission": permission,
    })
}

fn read_file() -> Value {
    json!({
        "operationId": "get_file",
        "summary": "Gives a file, such as an image of a product",
        "tags": ["files"],
        "parameters": [field("path", "key", true, &json!({"type": "string"}))],
        "responses": answer("application/octet-stream", &json!({"type": "string", "format": "binary"})),
        "security": [],
    })
}

fn visitor(version: u16) -> Value {
    let schema = json!({"type": "object", "required": ["visitor"], "properties": {"visitor": {"type": "string"}}});
    json!({
        "operationId": name(Method::Post, &format!("/v{version}/kernel/visitors")),
        "tags": ["kernel"],
        "summary": "Gives a new text for the header `Visitor`, for somebody who is not signed in",
        "parameters": [],
        "responses": answer(JSON, &schema),
        "security": [],
    })
}

fn own_description(address: &str) -> Value {
    json!({
        "operationId": name(Method::Get, address),
        "tags": ["kernel"],
        "summary": "Gives this description, without what only staff can use",
        "parameters": [],
        "responses": answer(JSON, &json!({"type": "object", "x-personal": false})),
        "security": [],
    })
}

/// The form of every error, see `error`.
fn problem() -> Value {
    let text = json!({"type": "string"});
    let one = json!({
        "type": "object",
        "required": ["field", "code", "message"],
        "properties": {"field": text, "code": text, "message": text},
    });
    json!({
        "type": "object",
        "required": ["title", "status", "detail", "code", "request_id"],
        "properties": {
            "title": text,
            "status": {"type": "integer"},
            "detail": {"type": "string", "description": "A sentence for people"},
            "code": {"type": "string", "description": "A stable word for programs"},
            "problems": {"type": "array", "items": one, "description": "The wrong fields, if the input is not valid"},
            "request_id": text,
        },
    })
}
