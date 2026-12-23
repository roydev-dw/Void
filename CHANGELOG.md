# Novedades de Void

## 0.2.14

- macOS: «Nueva pestaña de Void en la carpeta» desde Finder ahora abre la pestaña en la carpeta elegida (en 0.2.13 solo abría Void).

## 0.2.13

- macOS: clic derecho sobre una carpeta en Finder → «Nueva pestaña de Void en la carpeta» (en Servicios). Funciona con Void abierto o cerrado.
- Windows: «Abrir en Void» en el clic derecho del Explorador, sobre una carpeta o su fondo. Se activa en Configuración → Funciones.

## 0.2.12

- Los comandos que piden contraseña (mongosh, ssh) ya no reciben un Enter de más al pegarlos con un salto al final.
- Pegar texto copiado en Windows ya no mete Enters dobles, y un pegado no puede ejecutar nada por su cuenta.
- Tab completa comandos y rutas también en Windows.
- Si la configuración, la sesión o el historial están dañados, Void guarda una copia y te avisa.
- Los `cd`, `nvm use` y `git checkout` de los selectores quedan en el historial.

## 0.2.11

- «Acerca de» renovado: versión y estado de actualización, últimas novedades, créditos y enlaces.

## 0.2.10

- Configuración → Cuenta: exporta tus ajustes a un archivo e impórtalos después (se guarda una copia de los actuales).

## 0.2.9

- Doble clic en la barra superior: amplía o restaura la ventana, como en macOS y Windows.

## 0.2.8

- «Levantar» también relanza las pestañas cuyo comando quedó cortado al cerrar Void o al detenerlo.

## 0.2.7

- Protector de pantalla: tras unos minutos sin uso, una singularidad animada cubre la ventana; los comandos siguen corriendo.
- Se configura en Configuración → Apariencia: espera, velocidad, estrellas fugaces, hora y «Probar ahora».
- Workspaces: botón «Levantar N» bajo «X/Y corriendo» para arrancar de una vez lo que no corre.
- Las pestañas restauradas recuerdan el comando que corría al cerrar Void y «Levantar» lo vuelve a lanzar.

## 0.2.6

- Workspaces: «Levantar todo» y «Detener todo» arrancan o paran los comandos de sus pestañas.
- La tarjeta del workspace muestra cuántos servicios corren y cuáles fallaron.
- Las tarjetas muestran la dirección local del servidor y avisan si el puerto está ocupado.
- Opcional (Configuración → Funciones): Void muestra cuándo Claude trabaja y cuándo te necesita.
- La skill de Claude se actualiza sola, la barra ya no parpadea y la app pesa menos.

## 0.2.5

- Al renombrar, las flechas mueven el cursor.
- La salida de los comandos se ve como texto original; la vista estructurada queda en el botón.
- Selector de directorios: doble clic para entrar en una carpeta, ↵ o ⇥ para elegir la actual.
- Control remoto: los pedidos de Claude llegan juntos y se aprueban con «Permitir los N».
- El aviso de actualización sale en un solo lugar y la campana solo muestra «Ver novedades».

## 0.2.4

- Vista estructurada: ahora se puede seleccionar y copiar el texto (arrastrando y con ⌘C) sin pasar a «Texto original». «Copiar salida» del menú también funciona en esa vista.
- El botón «Texto original» / «Vista estructurada» ahora se ve como un botón: con icono, más grande y con estados al pasar el puntero y al pulsar.

## 0.2.3

- Límites de tu plan de Claude en la barra de estado: el uso de la ventana de 5 horas y de la semana, con su hora de reinicio (lee la sesión de Claude Code, sin modificarla). Se puede desactivar en Configuración con «Mostrar límites de Claude».

## 0.2.2

- Selector de temas renovado en Configuración → Apariencia: una lista compacta agrupada en «Propios de Void» (con Voidwalker primero) e «Importados», con la cantidad de temas en cada filtro. Al pasar el mouse por un tema, la vista previa de la derecha muestra cómo se ve una terminal con él; se aplica al hacer clic.

## 0.2.1

- Ícono renovado: la singularidad es más grande, el fondo violeta se distingue del Dock, la esfera tiene volumen y el anillo de luz es más grueso y brillante, con un campo de estrellas tenue.

## 0.2.0

- Promsole ahora se llama **Void**. El nombre y la nueva identidad se inspiran en la subclase de Vacío del Caminante del Vacío de Destiny 2.
- Nuevo tema **Voidwalker**, predeterminado para instalaciones nuevas: fondo casi negro con matiz violeta, una sola energía violeta (Nova) para el cursor, el prompt, la selección y el modo, y paneles teñidos del mismo matiz. Si ya tenías un tema elegido, se mantiene; Voidwalker está en Configuración → Apariencia.
- Nuevo ícono: una singularidad con su disco de luz inclinado, con una versión simplificada para los tamaños chicos.
- La hora de la barra de estado pasa a texto neutro: el color queda sólo para el modo.
- Los paquetes ahora se llaman `void-rift` (Homebrew, Scoop, npm y winget), la app es `Void.app` y el comando es `void-rift`.
- Tu configuración, historial y pestañas se pasan solos desde Promsole la primera vez que abres Void.
- La skill de Claude Code ahora se llama `void-rift`; Configuración te ofrece actualizarla.
- macOS vuelve a pedirte permiso para las notificaciones, porque cambió el identificador de la app.

## 0.1.23

- Ya puedes renombrar las pestañas dentro de un workspace: doble clic sobre la pestaña o clic derecho → «Renombrar pestaña».
- Menús con texto y columnas alineados: el placeholder del buscador arranca donde el texto de las filas, y en el selector de directorios la lista y la vista previa empiezan a la misma altura.

## 0.1.22

- Menús rediseñados con estilo de tarjeta (selectores de Node, directorios y ramas, paleta, historial, autocompletado, temas, renombrar y aprobación) y navegación completa con teclado: ↑/↓ con ciclo, Ctrl+P/N, Re Pág/Av Pág, Inicio/Fin, Enter o Tab para elegir y Esc para cerrar.
- `clear` (también `cls` y `reset`) ahora borra el contenido anterior y deja sólo el prompt.
- En la confirmación del control remoto puedes mover el foco entre botones con ←/→ o Tab.
- Promsole busca actualizaciones cada 10 minutos.

## 0.1.21

- Ahora puedes elegir en qué lado va la barra lateral: Configuración → Apariencia → «Posición de la barra lateral» (Izquierda o Derecha). También desde la paleta con «Mover barra lateral a la derecha/izquierda».
- La × para cerrar de las tarjetas de la barra lateral ya no queda pegada al borde: tiene 8 px de margen y los puntos de estado se alinean con ella.

## 0.1.20

- Nuevo diseño de bloques: cada comando es una tarjeta con la ruta · rama, el estado (● en curso, ✓ o ✗ salida N) y la duración. Los comandos sin salida, como cd, quedan como filas compactas.
- Salida estructurada: los pares «clave: valor» se muestran como tarjetas, las listas con ✓/✗/◌ con su estado y los avisos ⚠ como un banner ámbar. Con «Texto original» vuelves a ver la salida tal cual.
- Los avisos de actualización (por ejemplo, pnpm 11.20.0 → 12.26.0) aparecen en un pie con el comando sugerido; un clic lo escribe en la línea de comandos sin ejecutarlo.
- Barra lateral renovada: tarjetas con la ruta, la rama, el último comando, «▲ N avisos» y una barra de progreso para los programas que la informan (OSC 9;4). El buscador de pestañas usa una lupa.
- Arreglado: la cabecera de un comando encolado a veces mostraba la rama anterior.

## 0.1.19

- Terminal desplegable: con ⌥Espacio (Alt+Espacio en Windows) Promsole aparece sobre cualquier app y se esconde al repetirlo. En Configuración → Terminal desplegable eliges el atajo y la opción estilo Quake (mitad superior de la pantalla, siempre encima).
- Las líneas de recuadro en la salida de los comandos ahora son continuas y finas; al copiar se copian los caracteres reales.
- Nuevo atajo ⌘⇧N para crear un workspace.

## 0.1.18

- Los programas de pantalla completa (lazygit, htop, clientes de bases de datos…) se ven bien: las líneas de los recuadros son continuas, finas y alineadas, y los íconos ya no desplazan el resto de la fila.
- Arreglado: ⌘+clic sobre un enlace en la salida de un comando lo subrayaba pero no lo abría.

## 0.1.17

- Las notificaciones ya no avisan de comandos rutinarios (cd, ls, ll, dir, pwd, clear, cat…). Sí avisan de todo lo demás, como docker build o tus scripts, aunque empiecen con cd (por ejemplo cd app && make). Edita la lista en Configuración → Notificaciones → «No notificar estos comandos».
- Si actualizas con `brew upgrade` desde la terminal, Promsole lo detecta en menos de un minuto y te ofrece «Reiniciar ahora».

## 0.1.16

- Arrastra las pestañas de un workspace para reordenarlas. Una línea marca dónde va a quedar y la pestaña activa no cambia.
- Hipervínculos OSC 8: el texto que un programa marca como enlace se abre con ⌘+clic (Ctrl+clic en Windows), aunque la URL no se vea.
- La campanita ya no depende de la API de GitHub, que limita las consultas por red (en oficinas fallaba con «sin conexión»). Además revisa cada 6 horas.
- Arreglado: ⌘+clic en los enlaces de los bloques a veces no abría nada.

## 0.1.15

- Windows: la terminal ya no se queda congelada al abrir una pestaña. Promsole ahora responde la consulta de posición del cursor (`CSI 6n`) que ConPTY hace al arrancar (PR #9).
- Los programas que preguntan la posición del cursor (fzf, apps hechas con crossterm, algunos prompts) ya reciben respuesta en todas las plataformas.

## 0.1.14

- ⌘+clic (Ctrl+clic en Windows) abre enlaces: las URLs en el navegador y `archivo:línea` en tu editor (configúralo en Configuración → Enlaces).
- Los programas pueden copiar a tu portapapeles con OSC 52 (Neovim, tmux, SSH). Se puede desactivar en Configuración.
- Nueva acción de bloque "Copiar como Markdown": comando y salida listos para pegar.
- Windows: ya no parpadean consolas, el .exe tiene icono y "Abrir carpeta de datos" usa el Explorador (gracias a la PR #8).

## 0.1.13

- Las notificaciones ahora aparecen aunque Promsole esté en primer plano.
- El aviso dice qué terminó y dónde: "✓ Terminó: npm run build · En mi-proyecto · tardó 12 s" o "✗ Falló: …" con el código de salida.

## 0.1.12

- Las notificaciones al terminar un comando ahora son nativas de macOS: al hacerles clic se abre Promsole, ya no el Editor de Scripts.
- Se mantienen los sonidos: Glass cuando el comando termina bien y Basso cuando falla.
- La primera vez macOS te pide permiso para que Promsole muestre notificaciones.

## 0.1.11

- Historial de pestañas cerradas en el menú +: "Reabrir pestaña cerrada" (⇧⌘T) y "Pestañas cerradas" con las últimas 10, su carpeta y hace cuánto las cerraste.
- El historial se guarda entre sesiones; las pestañas cerradas en la sesión actual vuelven completas, con sus divisiones.
- Al pasar el mouse por la carpeta y los selectores de la barra de estado aparece un realce redondeado.

## 0.1.10

- La Configuración usa todo el ancho de la ventana.
- Botones con más aire y separados de su valor: "Abrir en Finder" ya no queda pegado a la ruta.
- Filas del mismo alto, y el campo Iniciales alineado con los botones y con borde.

## 0.1.9

- Notificaciones de macOS al terminar un comando, con sonido y una marca en la pestaña; se activan en Configuración, donde eliges desde cuántos segundos avisar. Gracias a @jonathanleivag (#6).
- La barra de pestañas se desplaza hacia el lado cuando hay muchas, con la rueda o la barra de scroll. Gracias a @jonathanleivag (#5).
- Tus alias y funciones del shell se reconocen como comandos válidos al escribir. Gracias a @jonathanleivag (#7).

## 0.1.8

- Arrastra archivos o carpetas desde Finder a la ventana y se pega su ruta, lista para usar en el prompt o en el programa que esté corriendo. Gracias a @jonathanleivag (#4).
- Íconos Nerd Font en la terminal: Neovim, eza, starship y compañía muestran sus íconos. Gracias a @jonathanleivag (#4).
- En los workspaces, la pestaña marcada ahora sigue a la que eliges (clic, ⌘1…9 o barra lateral).
- Los botones rojo, amarillo y verde de macOS quedan centrados con la barra superior.
- Tooltips con esquinas redondeadas, más aire y sin tapar lo que escribes.
- Tests que fallaban en Windows corregidos.

## 0.1.7

- Instala la skill de Promsole para Claude Code desde Configuración → Funciones → Claude Code: ves si está instalada o desactualizada y la instalas o actualizas con un botón. Gracias a @jonathanleivag (#3).
- Corrección menor en Windows: sin avisos del compilador en el control remoto.

## 0.1.6

- Después de actualizar, Promsole te ofrece "Reiniciar ahora": guarda tus pestañas y workspaces, se cierra y se vuelve a abrir en la versión nueva.
- En Windows te avisa que cierres y vuelvas a abrir la app para terminar.

## 0.1.5

- El buscador de la barra lateral usa el prompt ❯ en el color de acento del tema, igual que la línea de comandos.
- Iconos de la barra lateral dibujados, con el mismo tamaño y grosor, y alineados con el texto.
- Tarjetas de pestaña con espacio parejo, y el icono en color de acento solo en la pestaña activa.

## 0.1.4

- Campanita de novedades en la barra superior: un punto te avisa cuando hay una versión nueva y su panel te deja actualizar o buscar ahora.
- La barra superior queda solo con la campanita y tus iniciales, ahora entre llaves ({GP}) y en el color de acento del tema.
- El botón Actualizar ejecuta `brew update` antes de actualizar, para que Homebrew encuentre la versión nueva.

## 0.1.3

- Control remoto para agentes: Claude Code puede abrir pestañas, ejecutar comandos, leer su salida y armar workspaces en Promsole con `promsole ctl`, y cada acción la apruebas tú. Gracias a @jonathanleivag (#2).

## 0.1.2

- Aviso de nuevas versiones dentro de la app, con botón para actualizar con Homebrew o Scoop.
