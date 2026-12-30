# Research: Local days for daily jobs

## What Magento does

Read on 2026-12-30 in the public source of Magento 2.4. No code was taken.

- `Cron/Model/Schedule.php`: all times of the schedule are in the default time zone. A website can have another one, but it does not count here.
- `Catalog/Cron/RefreshSpecialPrices.php`: runs every hour, goes through all stores, and works where the local hour is 0. If this hour is missed, the day is not done later.
- `CatalogRule`: runs at 1:00, and calculates the begin and the end of a rule in the time zone of its website.
- Sales reports: run once, and convert the time of each order.

## Remember the day, and do not look at the hour

**Decision**: the last day of each job and channel is saved, and a later day is new.

**Refused**: only looking whether the local hour is 0, as Magento does. A server that is down in this hour leaves the day out. In some countries this hour does not exist on one day, or comes twice.

## Not one schedule for each channel

This was proposed first. The user chose the way of Magento. It needs no change of the schedule and of what staff see there.

## The module does not know the catalog

`new_days` gets the channels with their time zones. So a project without a catalog can still use the module `schedule`.

## Checks

5 deliberate mistakes were all noticed: any other day counts as new, a day can be done twice, a new channel begins at once, all jobs share their days, and the day is that of UTC.
