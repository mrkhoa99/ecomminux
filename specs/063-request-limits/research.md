# Research: Request limits

## Who is a sender

**Decision**: the network address.

**Rationale**: anybody can get a new visitor text or make up an access key for each request, so a limit for these stops nobody. To know whether a key works, the database must be
asked, and that is already work.

**Refused**: higher limits for apps with a key. They would be checked after the limit of the address anyway, and loading a file is one request.

## The address behind a proxy

**Decision**: `X-Forwarded-For`, from the end to the start, as long as the machine that has written a part is a named proxy.

**Rationale**: each proxy adds what it sees at the end. What a shopper sends stands before that. Programs that read the first part believe the shopper.

The same machine (`127.0.0.1` and `::1`) is named without a setting, because a proxy is often there, and the program listens only there without a setting.

**Refused**: believing the header from everybody. Then each request could have another made-up address.

## Two limits

**Decision**: requests in a minute, and requests at the same time.

**Rationale**: they stop different things. A few slow requests can keep all 10 connections to the database busy, and a limit for a minute does not notice them. So a sender has
8 places without a setting. Two connections of each kind are then always left for the others.

**Too many at the same time wait** and are not refused, because a page with 50 images is not a mistake. **Too many in a minute are refused**, because waiting would only make
the queue longer.

## The numbers

3,000 in a minute with 500 at once are about 20 pages at once with 25 requests each. An endpoint for passwords counts as 50, so these are 60 in a minute with 10 at once,
also for an office with one address.

## The memory

**Decision**: at 100,000 senders, those who have saved up again are forgotten, and in an attack also the others, except those with a request that is being answered.

**Rationale**: whoever has saved up again is like somebody new. In an attack from so many addresses, each of them is new anyway, so forgetting gives away nothing.

## One count for all copies

**Refused**: a table in PostgreSQL or a Redis server. The first is a write for each request, and the second one more program to run. The limit protects each copy,
and for this, its own count is right.
