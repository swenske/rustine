# Changelog

## [0.23.0](https://gitlab.sw-servers.net/swenske/rustine/compare/v0.22.0...v0.23.0) (2026-11-12)

### Features

* **hub:** drive a trainer: the road's grade, and Zwift's virtual gears ([e2a9312](https://gitlab.sw-servers.net/swenske/rustine/commit/e2a93120e3547b4cb006ceba98c6df8e8358f6a0))
* **server:** rides sent to Strava say they were ridden with Rustine ([baa52e1](https://gitlab.sw-servers.net/swenske/rustine/commit/baa52e12a30aca2252a8b3c9f5b9607c1c1ff157))
* the trainer follows the road, with 24 virtual gears on a Zwift-protocol trainer ([4733853](https://gitlab.sw-servers.net/swenske/rustine/commit/4733853201a657cccf6215340e8333dd5a06ffca))

## [0.22.0](https://gitlab.sw-servers.net/swenske/rustine/compare/v0.21.0...v0.22.0) (2026-11-12)

### Features

* shafts of sunlight in the woods where rays are traced ([55e5d38](https://gitlab.sw-servers.net/swenske/rustine/commit/55e5d38202b5298c07485a7407da26bf0eee25a6))

### Bug Fixes

* closing the game's window no longer turns ray tracing and DLSS off ([8c3817f](https://gitlab.sw-servers.net/swenske/rustine/commit/8c3817fdfd4cca8826d16a5c1ee4d9a9edd9b842))
* shadows hold still and the rider's is sharp where rays are traced ([d2c09c2](https://gitlab.sw-servers.net/swenske/rustine/commit/d2c09c21fb222ff2840ab9b0035f75ec90499880))

## [0.21.0](https://gitlab.sw-servers.net/swenske/rustine/compare/v0.20.0...v0.21.0) (2026-11-12)

### Features

* a route says what kind of road it is ([57f05ae](https://gitlab.sw-servers.net/swenske/rustine/commit/57f05ae51cbcc5611df6f36f02ac51ea9752ef0a))
* a side road opens onto the road ([8997825](https://gitlab.sw-servers.net/swenske/rustine/commit/8997825e5ed947077d4591f5ebcc4df39b5b83d3))
* a single-lane road and a street look like what they are ([7807b7d](https://gitlab.sw-servers.net/swenske/rustine/commit/7807b7d58da7bc53b4b6e71b8f6d6f167654fde7))
* **import:** a side road comes down to the road, and the road is not drawn twice ([d2cc2d1](https://gitlab.sw-servers.net/swenske/rustine/commit/d2cc2d117d45218f622781eee9587a246af86008))
* on a single-lane road a car pulls over for the rider and stays behind ([64f246d](https://gitlab.sw-servers.net/swenske/rustine/commit/64f246d02b89d5a3e9a193f4628d93907c5d9a0d))

### Bug Fixes

* **deploy:** a pipeline's log does not name the machine, and installers are kept by when they were published ([990a25b](https://gitlab.sw-servers.net/swenske/rustine/commit/990a25b80401125b0cc9c24fa44fec37b0fd4d39))
* far hillsides no longer flicker black where rays are traced ([00763a7](https://gitlab.sw-servers.net/swenske/rustine/commit/00763a7e678b161091e84d98c8ab0319f69bba1b))
* **import:** no tree on a path, in a stream or in the water ([fdbb0a0](https://gitlab.sw-servers.net/swenske/rustine/commit/fdbb0a00c75e0744b93b72481e0ae86415ddaa66))
* shadows with edges where rays are traced ([df71441](https://gitlab.sw-servers.net/swenske/rustine/commit/df71441f74958ea1de21a455e5ada999896e23aa))
* the ground is drawn where its cover is ([79c4317](https://gitlab.sw-servers.net/swenske/rustine/commit/79c4317306e9817b22bcb12ed4f59d7111b61367))
* trees on a path, in a stream or in the water are left out of a route ([23a9906](https://gitlab.sw-servers.net/swenske/rustine/commit/23a990694a6d9f83cc093446f9df99a0d33f1603))
* walkers and parked cars each keep to their strip of the verge ([4844045](https://gitlab.sw-servers.net/swenske/rustine/commit/484404545945a17aa84e6d2e4ffdb79da444fbcf))
