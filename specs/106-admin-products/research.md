# Research: Products in the admin

## Mistakes that were found while it was built

- New values of an option got their keys twice, so their variants lost the value. A test of `draft.ts` found it.
- After a new image, the page took the newest version of the product, and the next save would have written over the change of somebody else. A deliberate mistake that no test noticed led to it. Images have a version of their own.
- On a phone, the page of a product was wider than the screen. Hidden labels in the table were the reason. Screenshots showed it, and a test looks at it now.

## Checks

- 11 new tests in Chrome with a real shop, one of them with the example module and one part of each kind, and 9 new tests of `draft.ts`.
- 8 deliberate mistakes are noticed, such as writing over a change, a problem at the wrong line, and leaving without a question.
- **Times in a shop with 100,000 products**, while other tests were running on the same computer: the list 0.8 seconds, finding a name 0.1, a product with 1,000 variants 0.9, saving it 0.3 (limit: 1 second).
- The images for Docker were built and tried by hand: an image of a product comes through the web server of the admin.
- That somebody new adds a product in 3 minutes was **not** tried with a person.
