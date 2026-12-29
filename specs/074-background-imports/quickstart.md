# Quickstart: Imports in the background

1. Upload a file with 1,000 products, of which 3 are wrong, and start an import.
2. Kill the worker while it runs, and start it again.
3. Look at the import: 997 products and 3 refused lines, with their reasons.
4. Correct the 3 lines and import the file again: 3 added, 997 unchanged.
5. Save an address for every night, and start `import.nightly` by hand in the module `schedule`.
