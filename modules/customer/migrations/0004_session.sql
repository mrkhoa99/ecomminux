-- The framework kept the sessions of customers until spec 071. Its table is always there, also in a new database, and moving it
-- only changes names, so everybody stays signed in. Nothing after this change may touch a table of the framework.
ALTER TABLE kernel.session SET SCHEMA customer;
