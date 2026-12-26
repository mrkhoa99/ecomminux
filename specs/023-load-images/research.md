# Research: Load images

## 1. Who fetches the images?

**Decision**: a job for each image. The load only saves the addresses.

- One slow server does not stop the load, and one bad address does not stop the other images.
- *One job for each product*: after a failure, all its images would be fetched again.

## 2. What is a public address?

**Decision**: our own list of the ranges that are not public, from the registries of IANA. For IPv6, only `2000::/3` is
allowed, without the parts for documentation and for tunnels. An IPv6 address that holds an IPv4 address (`64:ff9b::/96`)
counts as that one. The standard library has `is_global`, but it is not stable yet.

## 3. When is it checked?

**Decision**: inside the name lookup of the HTTP client, so it uses exactly the addresses that were checked. An address with
a number instead of a name never gets there, so it is checked before each request. Redirects are followed by our own code,
at most 5, each with the same checks.

- *Look up the name first, check it, then connect*: the name can give another answer the second time. This is a well-known
  attack (DNS rebinding).
- A proxy from the environment would look up the names itself, so it is not used.

## 4. Where do images of staff stay?

**Decision**: every image that is not from this source keeps its place. The images of the source fill the other places in
the order of the line, and new ones come after the last of them.

- *File first, staff last*: a better main photo chosen by staff would move back every night.

## 5. When does an old photo go?

**Decision**: when all images of the list are there. If one of the new addresses is wrong, the old photos stay.

- *At once*: the product would have no photo for a minute, or for ever if the new address is wrong.

## 6. How is the next load fast?

The fingerprint of C13 also has the version of the images. When photos have arrived, this version is another one, so the
next load compares these lines once more. After that, they are passed over. A line with an image that failed is never
passed over, so that it is tried again.

## 7. Results

Measured on a laptop on 2026-12-26, without HTTP for the load, with one worker and a server on the same computer.

| What | Result | Limit |
|---|---|---|
| 5,000 products with 10,000 addresses | 10.6 s | 5 min for four times as many |
| The same file again | 0.1 s | 30 s for four times as many |
| The first load after 1,000 photos have arrived | 0.9 s | as above |
| 1,000 photos of 1,000 pixels | 8 s | 5 min |

On the internet, the time of the other server counts: with 0.5 s for each photo, a worker fetches about 30,000 an hour.

**Killed workers**: 300 photos, 20 kills, 19 of them while photos were being fetched. Every photo was there once, in the
right order.

**Hidden addresses**: 19 ways to write an address of the own computer, directly and behind a redirect. There was not one
connection.
