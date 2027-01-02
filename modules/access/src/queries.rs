//! What staff see about themselves, other staff and roles.

use ecomminux_kernel::api::{Page, PageRequest, Read};
use ecomminux_kernel::command::{CommandError, Version};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::types::Json;

#[derive(Deserialize, JsonSchema)]
pub(crate) struct NoInput {}

#[derive(Serialize, Deserialize, JsonSchema)]
pub(crate) struct NamedRole {
    id: i64,
    name: String,
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct Me {
    staff: i64,
    #[schemars(extend("x-personal" = true))]
    name: String,
    #[schemars(extend("x-personal" = true))]
    email: Option<String>,
    /// May do everything.
    owner: bool,
    roles: Vec<NamedRole>,
    permissions: Vec<String>,
}

/// Roles of `c` as JSON.
macro_rules! roles_of_caller {
    () => {
        "coalesce((SELECT jsonb_agg(jsonb_build_object('id', r.id, 'name', r.name) ORDER BY r.id)
             FROM access.caller_role g JOIN access.role r ON r.id = g.role_id
             WHERE g.caller_id = c.id), '[]')"
    };
}

pub(crate) async fn me(read: Read<NoInput>) -> Result<Me, CommandError> {
    let caller = &read.caller;
    let (Some(staff), Some(_)) = (caller.id(), caller.sign_in_id()) else {
        return Err(CommandError::UnknownCaller);
    };
    let db = read.database.read();
    let sql = concat!(
        "SELECT c.name, l.email, EXISTS (SELECT FROM access.caller_role g
             JOIN access.role r ON r.id = g.role_id WHERE g.caller_id = c.id AND r.owner), ",
        roles_of_caller!(),
        " FROM access.caller c LEFT JOIN access.login l ON l.caller_id = c.id WHERE c.id = $1"
    );
    type Row = (String, Option<String>, bool, Json<Vec<NamedRole>>);
    let row: Option<Row> = sqlx::query_as(sql).bind(staff).fetch_optional(db).await?;
    let (name, email, owner, Json(roles)) = row.ok_or(CommandError::UnknownCaller)?;
    let permissions = if owner {
        let all = read.database.permissions().await?;
        all.into_iter().map(|(name, _)| name).collect()
    } else {
        let sql = "SELECT DISTINCT p.permission FROM access.caller_role g
             JOIN access.role_permission p USING (role_id) WHERE g.caller_id = $1 ORDER BY 1";
        sqlx::query_scalar(sql).bind(staff).fetch_all(db).await?
    };
    Ok(Me {
        staff,
        name,
        email,
        owner,
        roles,
        permissions,
    })
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct Permissions {
    items: Vec<ListedPermission>,
}

#[derive(Serialize, JsonSchema)]
struct ListedPermission {
    name: String,
    description: String,
}

/// All at once, because a page for a role shows them all.
pub(crate) async fn permissions(read: Read<NoInput>) -> Result<Permissions, CommandError> {
    let all = read.database.permissions().await?.into_iter();
    let items = all.map(|(name, description)| ListedPermission { name, description });
    Ok(Permissions {
        items: items.collect(),
    })
}

#[derive(Serialize, sqlx::FromRow, JsonSchema)]
pub(crate) struct ListedRole {
    id: i64,
    version: Version,
    name: String,
    /// May do everything, and cannot be changed.
    owner: bool,
    permissions: Vec<String>,
}

pub(crate) async fn roles(
    read: Read<NoInput>,
    page: PageRequest,
) -> Result<Page<ListedRole>, CommandError> {
    let sql = "SELECT r.id, r.version, r.name, r.owner, ARRAY(SELECT p.permission
             FROM access.role_permission p WHERE p.role_id = r.id ORDER BY 1) AS permissions
         FROM access.role r WHERE r.id > coalesce($1::bigint, 0) ORDER BY r.id LIMIT $2";
    let list = sqlx::query_as(sql).bind(page.after::<i64>()?);
    let found = list.bind(page.one_more()).fetch_all(read.database.read());
    Ok(Page::new(found.await?, &page, |role: &ListedRole| role.id))
}

#[derive(Serialize, sqlx::FromRow, JsonSchema)]
pub(crate) struct ListedStaff {
    id: i64,
    #[schemars(extend("x-personal" = true))]
    name: String,
    /// Somebody without an address cannot sign in.
    #[schemars(extend("x-personal" = true))]
    email: Option<String>,
    active: bool,
    /// False until the invitation was used.
    has_password: bool,
    #[sqlx(json)]
    roles: Vec<NamedRole>,
}

pub(crate) async fn staff(
    read: Read<NoInput>,
    page: PageRequest,
) -> Result<Page<ListedStaff>, CommandError> {
    let sql = concat!(
        "SELECT c.id, c.name, l.email, c.active, l.password IS NOT NULL AS has_password, ",
        roles_of_caller!(),
        " AS roles FROM access.caller c LEFT JOIN access.login l ON l.caller_id = c.id
         WHERE c.kind = 'staff' AND c.id > coalesce($1::bigint, 0) ORDER BY c.id LIMIT $2"
    );
    let list = sqlx::query_as(sql).bind(page.after::<i64>()?);
    let found = list.bind(page.one_more()).fetch_all(read.database.read());
    Ok(Page::new(found.await?, &page, |one: &ListedStaff| one.id))
}
