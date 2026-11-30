# SunriseXR

Read this before changing the mod. The rule applies to every line, including later work.

## Less is more

- No backwards compatibility, fallbacks, aliases, or version gates.
- No stubs, unwired modules, or code written for a feature that is not in this build.
- If a path would be deleted when the next piece lands, it does not land now.
- Do not port another VR client's renderer, mixins, or gameplay. Behavior is the reference. The code is ours.
- OpenXR is named OpenXR. Do not add a provider trait, an "XR" alias, or a second entry point.

## Who owns what

This crate owns the OpenXR session: instance, actions, and the head pose. Sunrise owns the picture. The engine hooks are generic, so any mod can call them. This mod is the OpenXR caller.

## Current goal

The product is the OpenXR session. One predicted head pose becomes yaw and pitch, applied with `set_local_rotation`, so the server still gets one vanilla look packet per tick. Two world views are the headset picture: each camera is the head plus that eye's offset, the matrix is `openxr_projection`, and the color target is that eye's swapchain image. The frame ends with `xrEndFrame`.

The wgpu device is the Vulkan device OpenXR names. Buttons, the menu pointer, hand poses, and pose packets are later work. They are not represented here until they ship.

## Engine changes

A change Sunrise must grow goes to [sunrise-org/sunrise](https://github.com/sunrise-org/sunrise) from this workspace's `sunrise/` checkout, which is the [JPaulMora/sunrise](https://github.com/JPaulMora/sunrise) fork and is not part of this mod's history. One concern per pull request. Commits stay separate so either can be cherry-picked. Follow that repository's `AGENTS.md` and `CONTRIBUTING.md`.
