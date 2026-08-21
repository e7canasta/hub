# hub/Justfile
#
# Punto de entrada del workspace `hub`. Re-exporta las recetas de just/justfile
# (que a su vez importa hub.just y sdk.just). Asi `just <receta>` funciona desde
# la raiz del repo sin --justfile.
#
#   just db-fresh
#   just hub-status
#   just ciclo-fresco
#
# Nota: justfile_directory() dentro de los imports resuelve al directorio de
# este Justfile (la raiz), no al del parcial. Por eso hub_root se fija aqui,
# despues del import, para que sea la raiz del repo en cualquier contexto.

import "./just/justfile"

hub_root := justfile_directory()
just_dir := hub_root / "just"
