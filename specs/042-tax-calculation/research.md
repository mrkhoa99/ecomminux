# Research: Tax calculation

## 1. Taking the tax out of a price

**Decision**: `Amount::percentage_inside` in the kernel: amount x rate / (100% + rate), rounded once. `002-money` left it to this spec.

**Rationale**: all rounding of money stays in one place. Calculating the price without tax first, and then the tax from it, would round twice.

## 2. Where to round

**Decision**: once for each rate, for all lines and shipping together. The sum is then split over the lines by their value, with the splitting of the kernel.

**Rationale**: ten pens for EUR 0.02 each have EUR 0.04 tax at 20%, but nothing if each line is rounded. Invoices show the sum for each rate. Refunds (Y3) need the part of each line.
**Refused**: rounding each line. Some countries allow it too, and a module can do it.

A half goes up, as people expect. **Refused**: a setting for it. It can come when a country needs it.

## 3. Rates of a country together

**Decision**: one row for each country with all of its rates, saved together with a version.

**Rationale**: "standard 19 to 16, and reduced 7 to 5, from 1 July on" is one decision. With single rates, there is a moment with a wrong mix, or without a rate.

The standard class must have a rate without a start. So a country has either no rates at all, or one for every product and moment.

## 4. Missing is not zero

**Decision**: a country without rates and a market without settings are refused, with a code that says what is missing. A shop without tax enters 0%.

A class without its own rate gets the standard rate. **Rationale**: it is the usual rule in countries without a special rate, and nobody pays too little tax to the state by accident.

## 5. Classes

**Decision**: a class is a word that staff use in the rates. A product can only get one that some country has, so a typing mistake is noticed. There is no list of classes to look after.

The class belongs to the product, not to the variant. All sizes of a shirt have the same tax.

## 6. Shipping

**Decision**: a class, or in proportion to the value of the goods. Shipping that goes with the goods is split by rate before the tax is calculated, so it has the same sums as the lines.

## 7. The calculation is a service

**Decision**: `tax.calculation` gives only the rate and the tax of each line, and of the parts of shipping. This module calculates all sums from them.

**Rationale**: a replacement cannot give sums that do not add up. As for shipping rates, it has 5 seconds and never runs in the transaction of a command.

## 8. Results

Measured on a MacBook, with a release build and PostgreSQL 18 in Docker with 2 CPUs. The shop has 100,000 variants.

| Goal | Result |
|---|---|
| SC-001: 10,000 random orders | All are as in the simple calculation. 3,316 had several rates, 9,350 sums were rounded, and shipping was split 1,017 times |
| SC-002: 100 lines within 50 ms | middle 5.2 ms, 99% 13.2 ms, over 1,000 orders with 20 rates each. It includes the prices of the lines |
| SC-003: 10 callers | 100 changes, none lost |
