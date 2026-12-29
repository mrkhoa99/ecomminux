-- The framework kept staff, apps, agents, roles and keys until spec 069. Its tables are always there, also in a new
-- database, and moving them only changes names. Nothing after this change may touch a table of the framework.
ALTER TABLE kernel.caller SET SCHEMA access;
ALTER TABLE kernel.role SET SCHEMA access;
ALTER TABLE kernel.role_permission SET SCHEMA access;
ALTER TABLE kernel.caller_role SET SCHEMA access;
ALTER TABLE kernel.access_key SET SCHEMA access;

-- Who could manage access still can.
UPDATE access.role_permission SET permission = 'access.manage' WHERE permission = 'kernel.manage_access';
DELETE FROM kernel.permission WHERE name = 'kernel.manage_access';

-- For storage changes of other modules that rename a permission and were written before this one. They may run later.
CREATE VIEW kernel.role_permission AS SELECT role_id, permission FROM access.role_permission;
