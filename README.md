# SunriseXR

SunriseXR is a client mod that owns the OpenXR session. Sunrise owns the picture. The session is the goal of this crate. It is not in the source yet, and the template greeting is not the product.

The headset supplies look. Controller buttons press vanilla mappings. While a screen is open, the mod computes GUI pixels and calls `inject_pointer_move`, `inject_pointer_button`, and `inject_scroll`. Two world views, one per eye, take `openxr_projection`. One look packet goes out per tick.

Build and check with `cargo sunrise-mod build` and `cargo sunrise-mod check`.

## Less is more

Every line has to stay.

- No backwards compatibility, fallbacks, aliases, or version gates.
- No stubs, unwired modules, or code written for a feature that is not in this build.
- If a path would be deleted when the next piece lands, it does not land now.

OpenXR is named OpenXR. There is no second name for it and no provider trait. A change to Sunrise itself goes upstream as its own pull request, one concern per request, so a reviewer can take it or leave it.

## Releases

Follow [Releasing](https://github.com/sunrise-org/sunrise/blob/main/docs/modding/src/how-to/publish.md#releasing)
to register the repository and publish a version. `cargo sunrise-mod release patch` pushes the tag;
the generated `.github/workflows/sunrise-release.yml` calls Sunrise's shared workflow to build and
attest the source package. Commit `Cargo.lock` before releasing to keep the release's dependencies pinned.
