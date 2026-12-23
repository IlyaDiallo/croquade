# Croquade

Du storyboard à l'animation : on dessine d'abord les cases de son histoire, puis on les
anime image par image, au crayon ou avec des modèles en volume que l'on déplace et que
l'on plie sans les redessiner.

![Le storyboard](docs/storyboard.png)

## Télécharger

Les versions prêtes à l'emploi pour **Linux** et **Windows** se trouvent dans l'onglet
**Releases** du dépôt.

- Linux : décompressez `croquade-linux-x86_64.tar.gz` puis lancez `croquade`.
- Windows : décompressez `croquade-windows-x86_64.zip` puis lancez `croquade.exe`.

## Fonctions principales

- **Storyboard** : cases dessinées, plan, durée, action et dialogue, lecture de l'ensemble
  avec un mouvement continu entre les cases
- **Animation image par image** : une case = une image, l'image précédente visible en
  transparence, les modèles repris d'une image à la suivante, images intermédiaires
  calculées sur demande
- **Bibliothèque de modèles** : personnage, dinosaures, formes simples, avec un squelette
  pour plier la tête et les membres
- **Atelier 2D → 3D** : un dessin de côté et de face devient un modèle en volume, que l'on
  peint avec différentes brosses (feutre, pinceau, crayon, aquarelle, aérographe, poils)
- **Export** : vidéo MP4, GIF animé, suite d'images PNG, planche du storyboard

![L'animation image par image](docs/image-par-image.png)

![L'atelier 2D → 3D](docs/atelier.png)

Les projets et les modèles sont rangés dans `Documents/Animations Storyboard`.

## Compiler soi-même

Il faut [Rust](https://rustup.rs), un compilateur C++ et, sous Linux, les bibliothèques de
développement listées dans `.github/workflows/build.yml`. Ensuite :

```
cargo build --release
```

Le programme se trouve dans `target/release/`.

## Crédits

- Encodage vidéo : [OpenH264](https://github.com/cisco/openh264), © Cisco Systems,
  licence BSD (`licences/openh264-LICENSE.txt`).
- Interface : [egui](https://github.com/emilk/egui).

De la même famille : [Bobine](https://github.com/IlyaDiallo/bobine), montage vidéo.
