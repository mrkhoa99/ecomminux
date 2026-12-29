# Data model: Log file

No tables. The names of the files say everything: `<name>.<date>.<extension>`, and from the second file of a day on `<name>.<date>.<number>.<extension>`. The order of
date and number is the order of age.

In the backup: `<name>.<date>.<number>.<12 letters of the fingerprint>.<extension>.gz`.
