# Research: Addresses for staff

## Where `admin` stands

**Decision**: `/v1/admin/sales/orders`, directly after the version.

**Rationale**: a proxy needs one rule. With `/v1/sales/admin/orders` it would need one for each module.

**Refused**: a second port. Every operator would have to set it up, also those who do not need it.

## Who decides

**Decision**: the framework, by the permission.

**Rationale**: a module that chooses its own address can forget it. Then a request for staff would be open to the internet, and the operator would believe that it is closed.

## The word

**Decision**: `admin`, for owners, staff, apps and agents.

**Rationale**: people know it. `staff` would be wrong for an app.

## Old addresses

**Decision**: 404.

**Refused**: sending the client to the new address. A proxy rule would then protect nothing until the old addresses are gone.

## The list of public requests

**Decision**: a text file with one request on each line, such as `GET /v1/search/products`. The test says what is missing and what is too much.

**Rationale**: whoever reviews a change sees one line more in this file.

## Results

- **165 requests need a permission** and are below `/v1/admin`. 35 are public. None of the public ones is for staff.
- **Disguised addresses**, such as `/v1/%61dmin/...` or `/v1//admin/...`, answer 404 in the platform. The example of the guide was tried in nginx 1, which refuses them too.
- **Deliberate breaks**: 9 mistakes were put into the code, one at a time. The tests noticed all of them.
- **No module changed its endpoints**, so SC-002 is met.
