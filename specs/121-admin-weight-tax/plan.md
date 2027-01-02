# Plan: Weight and tax class of a product in the admin

- **Two parts in `catalog.product.panels`**, beside prices and stock: weight from `shipping`, tax from `tax`. They are not in the form of the product, because they have permissions of their own, and somebody who may set tax may not always edit products.
- **Weights get a page, the tax class a dialog**, as in W10 and W12: lists on a page, one setting in a dialog.
- **The page of weights works like the one of prices**: one line for each variant, one weight for all, only what is different is sent, and the problems of the shop are moved to the right line.
- **What is no weight becomes 0**, which the shop refuses at its field. W12 does the same for the prices by weight.
- **Weights are read 200 at a time**, because the variants are in the address of the request, and servers limit its length.
- **The countries of a class come from the rates of now**, with the function that the list of countries uses.
- **The test of the first order is a run of its own**, `npm run test:first-order`, as for the agents. All other tests begin with a shop that is set up, and would hide a missing step.

**Constitution**: no Rust, no new dependency, no change of the API. Permissions are checked by the API, and the buttons follow them. Two modules are in one spec, because each part is small and story 3 needs both. W12 did the same.
