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
- **Surface des cases** : une couleur et une image, chacune avec son opacité, sous le dessin de
  n'importe quelle case ; des images déposées sur la fenêtre deviennent des cases,
  que l'on réordonne en les glissant
- **Animation image par image** : une case = une image, l'image précédente visible en
  transparence, les modèles repris d'une image à la suivante, images intermédiaires
  calculées sur demande
- **Décor** : des plans à peindre (de face, de côté, sol, plafond) qui suivent la caméra,
  avec brouillard d'éloignement et défilement en boucle ; chaque scène peut s'ouvrir ou se
  fermer par un fondu de couleur
- **Modèles d'exemple** : un chat, un oiseau et un automate ; on leur donne un
  nom et ils deviennent ses propres objets
- **Squelettes** : humanoïde, quadrupède, oiseau, insecte, ou le sien, fait os par os et gardé
  pour d'autres dessins ; la queue du quadrupède a ses os, et l'on ajoute des doigts (de 1 à 8, avec
  ou sans pouce) au bout d'un membre
- **Atelier d'objets** : un dessin de face, ou de profil quand les deux flancs sont pareils,
  devient un modèle en volume ; l'autre vue est facultative. Une photo peut servir de fond
  et donner ses textures, et l'on peint avec différentes brosses (feutre, pinceau, crayon,
  aquarelle, aérographe, poils). L'onglet « Bouche » pose une bouche dessinée ou une mâchoire
  articulée, avec une forme pour chaque son (en attendant la synchronisation avec une voix).
  Ce que le profil montre mal se dessine à part, vu de dessus ou de face (ailes, queue en
  éventail, nageoires, oreilles…) :
  Croquade l'accroche au corps, fait l'autre côté par symétrie, et chaque partie bouge seule.
  Chaque vue se zoome à la molette
- **Export** : vidéo MP4, GIF animé, suite d'images PNG, planche du storyboard

![L'animation image par image](docs/image-par-image.png)

![L'atelier d'objets](docs/atelier.png)

![Le squelette d'un insecte](docs/squelette.png)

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
