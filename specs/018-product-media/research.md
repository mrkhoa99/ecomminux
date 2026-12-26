# Research: Product media

## 1. When an image is measured

- **Decision**: the platform measures each image while it is sent, and saves the width and height with the file. The command of the catalog reads them from PostgreSQL.
- It keeps the first 1 MB of an image in memory for this. The size is always near the start, but a JPEG can have large hidden data before it.
- If the size cannot be read, the file is still accepted by F17, because other modules may not care. The catalog then refuses it, together with all other problems of the request. The clean-up removes it after a day.
- **Not chosen**: the client says the size. It could be wrong, and then pages would jump while they load.

## 2. How an image is measured

- **Decision**: `imagesize` reads the size, and `kamadak-exif` reads whether the camera has turned the image. Both read only the start and never the pixels, so a small file that claims to be huge costs nothing.
- **Not chosen**: the crate `image`. It cannot read AVIF without a C library.
- **Tried** with 32 images: each type, animated ones, turned ones, and a JPEG with 700 KB of hidden data. Compared with Chrome:

| What | Result |
|---|---|
| JPEG and PNG that the camera has turned | Chrome turns them, so width and height change places |
| AVIF | `imagesize` already gives the turned size |
| WebP that the camera has turned | **Chrome does not turn it**, so its mark must be ignored |
| A JPEG with extra fill bytes between its parts | Chrome shows it, but `imagesize` cannot read it. This is allowed but rare. It is refused, with the advice to save the image again |

- A damaged file can claim any size. A side of more than 65,535 pixels counts as unreadable, because JPEG, GIF and WebP
  cannot have more.
- With these rules, 31 of the 32 images have the same size as in Chrome.
- 9.7 million damaged images in 25 seconds: no crash, and none took longer than 50 ms.

## 3. One command for the whole list

- **Decision**: the client sends the complete new list, as for the options of a product in C1. The order of the list is the order of the images, and what is left out is removed. So adding, moving, linking, describing and removing need only one command.
- **Not chosen**: one command for each kind of change. To move 5 images, a client would need 5 requests, and the page would show a mix in between.
- Fields that are left out of an image stay as they are, so moving images needs only their IDs.

## 4. A version for the images

- **Decision**: a column `images_version` in `product`. So a new photo does not get in the way of somebody who edits the name.
- The command locks the product first, as every change of a product does. An edit that removes the value "Red" and a request that links an image to it then wait for each other.
- After the product, it locks the languages, and then the files in the order of their IDs. So callers cannot wait in a circle.

## 5. Links

- **Decision**: a table with a row for each image and value. PostgreSQL refuses to delete a value that has one, so no link can point to nothing, even if our own check has a mistake.
- Which images a variant gets is calculated when the product is read. Nothing has to be updated when a variant is added.
- **Not chosen**: links to variants. A shirt in 10 colours and 8 sizes would need 8 for each photo, and each new size would start without images.

## 6. Texts

- **Decision**: the text in the main language is in the row of the image, and the others are in their own table, as for the labels in C11. A text in a language keeps that language in use.
- A missing text is `null` in the answer. Screen readers would read an invented one, such as "IMG_2041.jpg", aloud.

## 7. Speed

**Tried** with 100,000 products, 500,000 images and 2,000,000 texts:

| Query | Goal | Result |
|---|---|---|
| Main images for a page of 100 products | 200 ms for the whole page | 0.5 ms |
| 100 images of one product, with links and all texts | 100 ms for the whole product | 0.3 ms |
| Products without a text, if only one is missing | - | 0.39 s |
| Products without a text, if all are missing | - | 0.5 ms |

## 8. Results

Measured on 2026-12-26 with a release build, 100,000 products, 500,000 images and 5 languages.

| What | Goal | Result |
|---|---|---|
| The largest product, with 100 images and 1,000 variants | 100 ms | normally 14 ms, 18 ms at most |
| The same for a reader, in a language | 100 ms | 8 ms at most |
| A page of a channel with main images | 200 ms | 4 ms at most |
| A page of all products with main images | - | 3 ms at most |
| Save 100 images with links and texts | - | 69 ms at most |
| Products without a French text, if only one is missing | - | 0.43 s at most |

- **SC-001**: 8 photos are added, ordered, linked and described with one request, in a test over HTTP.
- **SC-002**: one link for each photo. A new size got its images without any other request.
- **SC-003**: 10 callers made 638 accepted changes in 7 seconds, while 31 option values, 13 languages and 898 files went
  away. Nothing pointed to something that was gone, and every used file was still there.
