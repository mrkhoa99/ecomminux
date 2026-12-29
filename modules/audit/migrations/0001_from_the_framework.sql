-- The framework kept the audit record until spec 068. Its tables are always there, also in a new database, and moving
-- them only changes names. Nothing after this change may touch a table of the framework.
ALTER TABLE kernel.audit SET SCHEMA audit;
ALTER TABLE audit.audit RENAME TO entry;
ALTER TABLE kernel.audit_change SET SCHEMA audit;
ALTER TABLE audit.audit_change RENAME TO entry_change;
ALTER TABLE audit.entry_change RENAME COLUMN audit_id TO entry_id;

-- Who could read it still can.
UPDATE kernel.role_permission SET permission = 'audit.view' WHERE permission = 'kernel.read_audit';
DELETE FROM kernel.permission WHERE name = 'kernel.read_audit';
