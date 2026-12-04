# Instalar Surco en el iPhone

*[English version](iphone.en.md)*

Surco no está en la App Store. Se instala gratis con **SideStore**, una app que firma otras apps con tu propia cuenta de Apple. La primera vez hace falta una computadora con Windows; después todo se hace desde el iPhone.

Lleva unos 20 minutos. Hacelo con calma y en orden.

## Qué necesitás

- Un **iPhone con iOS 17 o más nuevo**, con código de desbloqueo.
- Una **computadora con Windows 10 u 11 de 64 bits** (también sirve una Mac o Linux; los pasos son parecidos).
- El **cable USB** del iPhone.
- Una **cuenta de Apple** (Apple ID). Alcanza con la gratuita; puede ser la misma del iPhone u otra.
- **Wifi**. SideStore no instala ni renueva apps con datos móviles.

## Parte 1: preparar la computadora

1. **Instalá iTunes desde la página de Apple**: [apple.com/itunes/download/win64](https://www.apple.com/itunes/download/win64). Trae los controladores para que Windows reconozca el iPhone. No hace falta abrirlo ni iniciar sesión.
   - Si ya tenés iTunes de la Microsoft Store, en general también anda. Si no funciona, probá con la app **Dispositivos Apple** de la Microsoft Store.
2. **Instalá iloader**, el programa que pone SideStore en el iPhone: bajá [iloader-windows-x64.msi](https://github.com/nab138/iloader/releases/latest/download/iloader-windows-x64.msi), abrilo y seguí el instalador.

## Parte 2: preparar el iPhone

1. En la App Store, instalá **[LocalDevVPN](https://apps.apple.com/app/localdevvpn/id6755608044)** (gratis). SideStore la usa para instalar y renovar apps desde el propio iPhone. No manda tus datos a ningún lado: es una VPN local.
2. Abrila y tocá **Connect**. Si pregunta **Permitir configuraciones de VPN**, tocá **Permitir** y poné tu código.

## Parte 3: instalar SideStore

1. Conectá el iPhone a la computadora con el cable. Si el iPhone pregunta **¿Confiar en esta computadora?**, tocá **Confiar** y poné tu código.
2. Abrí **iloader** en la computadora.
3. Iniciá sesión con tu cuenta de Apple. Escribí la contraseña tal cual: distingue mayúsculas y minúsculas.
4. Elegí tu iPhone en la lista.
5. Tocá **Install SideStore (Stable)** y esperá a que termine.

Ya podés desconectar el cable. No hace falta volver a usar la computadora (salvo en los casos de [Si algo sale mal](#si-algo-sale-mal)).

## Parte 4: habilitar SideStore en el iPhone

El iPhone no deja abrir SideStore hasta que confiás en tu propia cuenta y activás el modo desarrollador.

1. Andá a **Ajustes › General › VPN y gestión de dispositivos**.
2. En **App de desarrollador**, tocá tu cuenta de Apple.
3. Tocá **Confiar en "tu cuenta"** y confirmá. (En iOS 18 o más nuevo aparece **Permitir y reiniciar**: tocalo y poné tu código.)
4. Andá a **Ajustes › Privacidad y seguridad**, bajá hasta el final y activá **Modo de desarrollador**. El iPhone se reinicia.
5. Cuando vuelva a prender, va a preguntar si querés activar el modo desarrollador: tocá **Activar** y poné tu código.

## Parte 5: primer arranque de SideStore

1. Abrí **LocalDevVPN** y tocá **Connect** (tiene que estar conectada cada vez que SideStore instala o renueva algo).
2. Abrí **SideStore** e iniciá sesión con **la misma cuenta de Apple** que usaste en iloader.
3. Andá a la pestaña **My Apps** y tocá el contador **7 DAYS** que está al lado de SideStore. Esto termina de configurarlo.
4. Si pregunta si querés revocar o crear un certificado nuevo, tocá **Yes** o **Refresh Now**.

No instales nada antes de este paso: SideStore tiene que renovarse a sí mismo primero.

Si al iniciar sesión aparece un error **401** o **-45063**, mirá [Si algo sale mal](#error-401-o-adi-native-error--45063-al-iniciar-sesión).

## Parte 6: instalar Surco

1. En SideStore, andá a la pestaña **Sources** (Fuentes) y tocá **+**.
2. Pegá esta dirección y confirmá:

   ```
   https://devmathiux.github.io/Surco/sidestore.json
   ```

3. Abrí la fuente **Surco** que acaba de aparecer y tocá el botón de instalar al lado de **Surco** (dice **GET** o **FREE**, según la versión de SideStore).
4. Esperá a que termine. Surco aparece en la pantalla de inicio como cualquier app.

Listo. En Surco, andá a **Biblioteca** y pegá el link de una playlist de Spotify, YouTube o YouTube Music para empezar. Si ya usás Surco en la compu, en **Ajustes › Cuenta** entrás con el mismo mail y aparecen tus playlists.

## Cómo se mantiene

**Cada 7 días.** Con una cuenta gratuita de Apple, las apps instaladas así duran 7 días. SideStore las renueva solo en segundo plano, siempre que haya wifi y LocalDevVPN esté conectada. Para asegurarte, abrí SideStore una vez por semana, entrá a **My Apps** y tocá **Refresh All**. Si se pasan los 7 días, Surco no abre hasta que lo renovás desde SideStore: **tus playlists y ajustes no se pierden**.

**Actualizaciones.** Cuando sale una versión nueva de Surco, SideStore la muestra en **My Apps** con un botón **Update**.

**Límite de apps.** La cuenta gratuita permite **3 apps a la vez** instaladas así, contando a SideStore (o sea, Surco y una más). Además, Apple deja registrar como mucho **10 apps distintas por semana**; instalar y borrar la misma app varias veces no suma de más, pero probar muchas apps distintas sí.

## Si algo sale mal

### Error 401 o "ADI native error -45063" al iniciar sesión

Es un problema conocido de SideStore con el servidor de "anisette" (el que le hace creer a Apple que la sesión viene de una computadora). No es tu contraseña. Se arregla en los ajustes de SideStore:

1. **Settings › User Customizations › On-Device Anisette**: apagalo.
2. **Settings › Anisette Servers**: elegí otro servidor y apagá **Enable Auto Rotation**. El que nos funcionó es `https://mac-ani.jkcoxson.com` (en la lista aparece como **jkcoxson**). También podés probar **SideStore (new)**.
3. **Settings › User Customizations › Anisette Client Config**: bajá, tocá **Remote Server Sync** y guardá con **Save as Overrides**.
4. Si sigue fallando, en ese mismo lugar completá **Client Info** con esto y guardá:

   ```
   <MacBookPro13,3> <Mac OS X;26.6;25F84> <com.apple.AuthKit/1 (com.apple.akd/1.0)>
   ```

5. **Settings › User Customizations › Reset adi.pb**, eligiendo la opción que **mantiene los headers** (keep headers).
6. Cerrá SideStore del todo (deslizalo hacia arriba en el selector de apps), abrilo y volvé a iniciar sesión.

Si no anda, repetí los pasos con otro servidor de la lista.

**Ojo:** no toques **Reset to Defaults** (borra todo lo que configuraste) y no revoques certificados para arreglar este error: no tiene que ver y podés perder las apps instaladas.

### "No se pudo conectar" o errores al instalar o renovar

- Revisá que estés con **wifi** y que **LocalDevVPN** diga conectada.
- Apagá cualquier bloqueador de anuncios o DNS (por ejemplo NextDNS o AdGuard) mientras SideStore trabaja.
- Cerrá y volvé a abrir SideStore y LocalDevVPN.
- Si después de actualizar o restaurar el iPhone sigue fallando, el archivo de emparejamiento venció: conectá el iPhone a la computadora, abrí iloader y usá **Manage Pairing File › Place in All Apps**.

### Surco no abre

Seguramente se pasaron los 7 días. Conectá LocalDevVPN, abrí SideStore, andá a **My Apps** y tocá el contador de Surco para renovarlo. Si SideStore tampoco abre, volvé a instalarlo con iloader desde la computadora (Parte 3); tus datos de Surco quedan.

### "No podés registrar más de 10 App IDs"

Apple limita las apps distintas por semana. Esperá a que se libere alguna (el contador está en **My Apps**) y volvé a probar.

## Otras formas

El archivo `Surco-<versión>-ios.ipa` está en cada [release](https://github.com/devMathiuX/Surco/releases/latest). Lo podés instalar con AltStore, Sideloadly (desde la computadora, también con cuenta gratuita) o Xcode. Con Sideloadly no hay renovación automática: cada 7 días hay que volver a instalarlo desde la compu.

La guía oficial de SideStore, por si algo cambió: [docs.sidestore.io](https://docs.sidestore.io).
