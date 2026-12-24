# Research: Money

Checked on 2026-12-24.

## 1. How to hold an amount

- **Decision**: a 64-bit whole number of the smallest unit, plus the currency. USD 12.50 is `1250`.
- **Rationale**: it is exact, fits PostgreSQL's `bigint`, and makes a wrong number of decimals impossible.
- **Alternatives**: a decimal library (it can hold USD 0.001, which no one can pay). PostgreSQL's `money` type (its decimals depend on a server setting, and it has no currency).

## 2. How to hold a unit price

- **Decision**: a 64-bit whole number of millionths. USD 0.0125 is `12500`. It is a different type from `Amount`, so the compiler refuses to mix them.
- **Rationale**: the same method as amounts, exact, and no new dependency. The largest price is about 9 trillion in any currency.
- **Alternatives**: PostgreSQL `numeric` with a decimal library. It is easier to read in SQL, but adds a dependency and a second kind of arithmetic.
- **Cost**: a person who reads the table must divide by 1,000,000. The column name says so: `price_micros`.

## 3. How to split

- **Decision**: round every part down, then give the leftover units to the parts with the largest remainders, and to the earlier part when they are equal. Split a negative amount as a positive one, then change the sign.
- **Tested** with a throwaway program: of 1,000,000 random cases, 998,448 were split and every one added up exactly. The other 1,552 had no weight above zero and were refused, as they should be. The largest positive and negative amounts also worked. A part with weight zero never received a unit.
- **Weights** are whole numbers of zero or more. A line with a negative value cannot be a weight.

## 4. Rounding

- **Decision**: three rules: half away from zero (the default), half to even, and toward zero. The caller always names the rule in the call, so it can be seen in review.
- **Rationale**: tax rules differ by country, so spec T1 needs a choice. More rules are easy to add when a real case needs one.

## 5. Percentages

- **Decision**: a small `Rate` type, exact to 0.0001%. A US tax of 8.875% is held as 88,750 millionths.
- **Rationale**: FR-006 needs percentages, and a floating point percentage would break principle IV.
- **Not included**: taking the tax out of a price that already includes it. That belongs to spec T1.

## 6. Which currencies

- **Decision**: a table in the code, made from the official ISO 4217 list published on 2026-09-17. It has 178 codes. We support the 165 that have a defined number of decimals, and leave out 13 such as gold and test codes.
- **Decimals**: 139 currencies have 2, 17 have none, 7 have 3, and 2 have 4.
- **Rule**: never remove a currency or change its decimals after a release, because old orders use it.
- **Alternatives**: the `iso_currency` crate. It is one more dependency, and an update could change stored amounts without our review.
- **Note for spec Y1**: a payment provider can use different decimals from ISO for some currencies. The provider's adapter must convert them.

## 7. JSON

- **Decision**: `{"amount": "12.50", "currency": "USD"}`, with the amount as text.
- **Rationale**: JavaScript cannot hold every 64-bit whole number exactly. People and AI agents also misread `1250` as 1,250 dollars, and JPY has no cents.
- **Reading**: fewer decimals are accepted (`"12.5"`), more are refused (`"12.505"`). A JSON number is refused.

## 8. No `+` operator

- **Decision**: `a.add(b)?`, not `a + b`.
- **Rationale**: adding can fail, by mixing currencies or by being too large. In Rust, `+` could only crash the program in that case.

## 9. Not included

- Quantities that are not whole numbers. A shop that sells by weight can price one gram, because unit prices have 6 decimals.
- Currency conversion, and local formats such as `12,50 €`. Both are out of scope in the spec.
