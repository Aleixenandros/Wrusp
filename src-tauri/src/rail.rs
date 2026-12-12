//! Barra lateral, atajos de teclado y contador de no leídos, inyectados en
//! todas las vistas.
//!
//! La barra vive *dentro* de la vista visible, tanto sobre WhatsApp Web como
//! sobre la página de ajustes. Así conserva exactamente el mismo estado y
//! comportamiento en todos los perfiles y plataformas.
//!
//! No se concede IPC de Tauri a las páginas de whatsapp.com. Para hablar con
//! Rust, este script pide `wrusp://…` con `fetch`: lo atiende el esquema
//! propio registrado en `main`. Si no estuviera disponible se recurre a la
//! navegación, que el manejador intercepta y cancela (ver ADR-012).
//!
//! El script se parte en dos: `runtime_script` (la maquinaria, se inyecta una
//! vez al crear la vista y sabe *qué* vista es) y `state_script` (los datos,
//! que se reenvían por `eval` cada vez que cambian las cuentas o el tema).

use crate::config::Account;

/// Ancho de la barra en píxeles CSS.
pub const WIDTH: u32 = 60;

/// ¿Se pega este carácter al anterior para formar un solo símbolo en pantalla?
/// Marcas combinantes, selectores de variante, tonos de piel, la tecla
/// envolvente y las etiquetas de las banderas regionales.
fn se_pega(c: char) -> bool {
    matches!(
        c as u32,
        0x0300..=0x036F
            | 0x1AB0..=0x1AFF
            | 0x1DC0..=0x1DFF
            | 0x20D0..=0x20FF
            | 0xFE00..=0xFE0F
            | 0xFE20..=0xFE2F
            | 0x1F3FB..=0x1F3FF
            | 0xE0020..=0xE007F
            | 0xE0100..=0xE01EF
    )
}

fn indicador_regional(c: char) -> bool {
    matches!(c as u32, 0x1F1E6..=0x1F1FF)
}

/// El primer símbolo de `texto` tal como se ve: una letra con sus acentos, un
/// emoji con su tono de piel, una familia unida con `ZWJ` o una bandera, y lo
/// que queda detrás.
///
/// A mano y sin tablas completas de Unicode: basta para un avatar. Hasta la
/// 0.4.26 la barra cogía el primer carácter —medio emoji compuesto— y la
/// página de ajustes la primera unidad UTF-16, que de «😃 Trabajo» sacaba
/// medio par suplente (A17).
fn primer_simbolo(texto: &str) -> (&str, &str) {
    const ZWJ: char = '\u{200D}';
    let mut indices = texto.char_indices().peekable();
    let Some((_, primero)) = indices.next() else {
        return ("", "");
    };
    // Una bandera son dos indicadores regionales.
    if indicador_regional(primero) {
        if let Some((_, segundo)) = indices.peek().copied() {
            if indicador_regional(segundo) {
                indices.next();
            }
        }
    }
    while let Some((i, c)) = indices.peek().copied() {
        if se_pega(c) {
            indices.next();
        } else if c == ZWJ {
            // El `ZWJ` une con lo que venga detrás; solo al final, se suelta.
            indices.next();
            if indices.next().is_none() {
                return (&texto[..i], "");
            }
        } else {
            return texto.split_at(i);
        }
    }
    (texto, "")
}

fn en_mayusculas(simbolo: &str) -> String {
    simbolo.chars().flat_map(char::to_uppercase).collect()
}

/// Iniciales que se muestran en el avatar de una cuenta: el primer símbolo de
/// cada una de sus dos primeras palabras. Es la única implementación: la
/// barra nativa, la inyectada y la lista de Ajustes usan esta.
pub fn initials(name: &str) -> String {
    let letters: String = name
        .split_whitespace()
        .take(2)
        .map(|word| en_mayusculas(primer_simbolo(word).0))
        .collect();
    if letters.is_empty() {
        "?".into()
    } else {
        letters
    }
}

/// Las etiquetas de los avatares de una lista de cuentas: sus iniciales, y
/// algo más cuando dos coinciden (D02). «Trabajo» y «Tienda» serían las dos
/// «T»: pasan a «Tr» y «Ti». Si ni así se distinguen —«Juan Pérez» y «Julia
/// Pons»—, llevan su número de orden: «JP¹» y «JP²».
pub fn labels(names: &[&str]) -> Vec<String> {
    const ORDEN: [&str; 9] = ["¹", "²", "³", "⁴", "⁵", "⁶", "⁷", "⁸", "⁹"];
    let base: Vec<String> = names.iter().map(|n| initials(n)).collect();
    let mut etiquetas = base.clone();
    for i in 0..base.len() {
        let grupo: Vec<usize> = (0..base.len()).filter(|j| base[*j] == base[i]).collect();
        if grupo.len() < 2 || grupo[0] != i {
            continue;
        }
        // Primer intento: dos símbolos de la primera palabra.
        let largas: Vec<String> = grupo
            .iter()
            .map(|j| {
                let palabra = names[*j].split_whitespace().next().unwrap_or_default();
                let (uno, resto) = primer_simbolo(palabra);
                format!("{}{}", en_mayusculas(uno), primer_simbolo(resto).0)
            })
            .collect();
        let distintas = largas
            .iter()
            .enumerate()
            .all(|(a, l)| !largas[..a].contains(l) && !base.contains(l));
        for (orden, j) in grupo.iter().enumerate() {
            etiquetas[*j] = if distintas {
                largas[orden].clone()
            } else {
                match ORDEN.get(orden) {
                    Some(n) => format!("{}{n}", base[*j]),
                    None => format!("{}{}", base[*j], orden + 1),
                }
            };
        }
    }
    etiquetas
}

/// Componentes de un color `#rrggbb`, o `None` si no lo es.
fn rgb(color: &str) -> Option<[f64; 3]> {
    if color.len() != 7 || !color.starts_with('#') || !color.is_ascii() {
        return None;
    }
    let canal = |i: usize| u8::from_str_radix(&color[i..i + 2], 16).ok().map(f64::from);
    Some([canal(1)?, canal(3)?, canal(5)?])
}

/// Luminancia relativa de un color, como la define WCAG 2.
fn luminancia(color: &str) -> Option<f64> {
    let lineal = |c: f64| {
        let c = c / 255.0;
        if c <= 0.03928 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let [r, g, b] = rgb(color)?;
    Some(0.2126 * lineal(r) + 0.7152 * lineal(g) + 0.0722 * lineal(b))
}

/// Contraste entre dos colores `#rrggbb` (de 1 a 21). Con uno que no se
/// entiende, 1: no se da por legible lo que no se puede medir.
pub fn contrast(a: &str, b: &str) -> f64 {
    match (luminancia(a), luminancia(b)) {
        (Some(a), Some(b)) => (a.max(b) + 0.05) / (a.min(b) + 0.05),
        _ => 1.0,
    }
}

/// Negro o blanco: el que mejor se lea sobre `fondo`. Los números de las
/// insignias iban siempre en blanco, también sobre el verde de WhatsApp
/// (contraste 2:1) o sobre un amarillo elegido por el usuario (D02).
pub fn text_on(fondo: &str) -> &'static str {
    if contrast("#000000", fondo) >= contrast("#ffffff", fondo) {
        "#000000"
    } else {
        "#ffffff"
    }
}

/// Color de acento de una cuenta, validado, o el verde de WhatsApp.
pub fn accent(color: Option<&str>) -> &str {
    match color {
        Some(c) if rgb(c).is_some() => c,
        _ => "#25d366",
    }
}

/// Colores de la barra según el tema: fondo, borde, botón, texto y botón bajo
/// el ratón. Los comparten la barra nativa y la inyectada.
pub fn palette(dark: bool) -> [&'static str; 5] {
    if dark {
        ["#10151a", "#2b343d", "#1f2a30", "#e9edef", "#2b3942"]
    } else {
        ["#ededed", "#d8dcdb", "#ffffff", "#333333", "#f5f6f6"]
    }
}

/// Color del texto de un botón de cuenta sin seleccionar: el de la cuenta si
/// se lee sobre el botón (3:1, el mínimo para texto grande y en negrita), y si
/// no, el del tema.
pub fn button_text(color: Option<&str>, dark: bool) -> &str {
    let [_, _, boton, texto, _] = palette(dark);
    let acento = accent(color);
    if contrast(acento, boton) >= 3.0 {
        acento
    } else {
        texto
    }
}

/// Nombre accesible —y texto de ayuda— del botón de una cuenta: nombre,
/// silencio, no leídos y atajo.
pub fn account_title(name: &str, muted: bool, unread: u32, index: usize) -> String {
    let mut titulo = name.to_string();
    if muted {
        titulo.push_str(", silenciada");
    }
    match unread {
        0 => {}
        1 => titulo.push_str(", 1 mensaje sin leer"),
        n => titulo.push_str(&format!(", {n} mensajes sin leer")),
    }
    if index < 9 {
        titulo.push_str(&format!("  (Ctrl+{})", index + 1));
    }
    titulo
}

/// Datos de la barra. Se evalúa en la vista cada vez que cambian.
pub fn state_script(
    accounts: &[Account],
    active: &str,
    dark: bool,
    unread: &std::collections::HashMap<String, u32>,
) -> String {
    let nombres: Vec<&str> = accounts.iter().map(|a| a.name.as_str()).collect();
    let etiquetas = labels(&nombres);
    let items: Vec<serde_json::Value> = accounts
        .iter()
        .zip(etiquetas)
        .enumerate()
        .map(|(i, (acc, etiqueta))| {
            let n = unread.get(&acc.id).copied().unwrap_or(0);
            let acento = accent(acc.color.as_deref());
            serde_json::json!({
                "id": acc.id,
                "name": acc.name,
                "initials": etiqueta,
                "unread": n,
                "muted": acc.muted,
                // Los colores van ya resueltos: la página no decide contrastes.
                "accent": acento,
                "text": button_text(acc.color.as_deref(), dark),
                "badgeText": text_on(acento),
                "title": account_title(&acc.name, acc.muted, n, i),
            })
        })
        .collect();
    let [fondo, borde, boton, texto, _] = palette(dark);
    let state = serde_json::json!({
        "accounts": items,
        "active": active,
        "dark": dark,
        "width": WIDTH,
        "colors": { "bg": fondo, "border": borde, "button": boton, "text": texto },
    });
    format!("window.__wruspState = {state}; window.__wruspRender && window.__wruspRender();")
}

/// Le dice a la vista si tiene que dibujar la barra (`true`) o si la barra es
/// nativa y la página no debe pintar ni desplazar nada (`false`). Va antes
/// que `runtime_script`.
pub fn mode_script(en_pagina: bool) -> String {
    format!("window.__wruspBarraEnPagina = {en_pagina};")
}

/// Maquinaria de la barra para la vista `own` (`settings` o el id de cuenta).
pub fn runtime_script(own: &str) -> String {
    let own = serde_json::to_string(own).unwrap_or_else(|_| "\"\"".into());
    format!(
        r#"(function () {{
  if (window.__wruspReady) return;
  window.__wruspReady = true;
  window.__wruspSelf = {own};
  // Con la barra nativa (GTK, en Linux; ver `rail_gtk`) la página no dibuja
  // nada ni se desplaza: quedan los atajos, el contador y el canal con Rust.
  const barraEnPagina = window.__wruspBarraEnPagina !== false;

  // Las órdenes viajan como petición de red al esquema propio `wrusp://`, no
  // como navegación: dos navegaciones en el mismo instante se pisan y se
  // perdían avisos (notificación y contador llegan juntos). En la página de
  // ajustes, que es nuestra y no trae CSP, va por esa vía rápida.
  //
  // Sobre WhatsApp esa petición no sale nunca —su CSP no admite esquemas
  // propios en `connect-src`— y entra la navegación, que Rust también
  // intercepta. Así que, tras el primer rechazo, la vista va directa a la
  // navegación: cada intento dejaba un error de CSP en el registro (casi todo
  // lo que se escribía en él) y una petición fallida más. Las navegaciones
  // salen en cola y separadas, para que dos órdenes seguidas no se pisen.
  let soloNavegar = false;
  let libre = 0;
  const navegar = (url) => {{
    const ahora = Date.now();
    const cuando = Math.max(ahora, libre);
    libre = cuando + 60;
    if (cuando === ahora) window.location.href = url;
    else setTimeout(() => {{ window.location.href = url; }}, cuando - ahora);
  }};
  const go = (path) => {{
    const url = 'wrusp://' + path;
    if (soloNavegar) {{ navegar(url); return; }}
    try {{
      fetch(url, {{ method: 'POST', mode: 'cors', keepalive: true }}).catch(() => {{
        soloNavegar = true;
        navegar(url);
      }});
    }} catch (e) {{
      soloNavegar = true;
      navegar(url);
    }}
  }};
  // El puente de ficheros lo usa para avisar de un pegado (ver `filedrop`).
  window.__wruspOrden = go;
  const st = () => window.__wruspState || {{ accounts: [], active: '', dark: false, width: 60 }};

  // ── Barra lateral ───────────────────────────────────────────
  // Los colores llegan resueltos desde Rust (`state_script`), contraste
  // incluido: aquí solo se pintan.
  const col = () => st().colors || {{ bg: '#ededed', border: '#d8dcdb', button: '#ffffff', text: '#333333' }};
  function ensureStyle() {{
    const s = st();
    const c = col();
    let style = document.getElementById('wrusp-rail-style');
    if (!style) {{
      style = document.createElement('style');
      style.id = 'wrusp-rail-style';
      (document.head || document.documentElement).appendChild(style);
    }}
    style.textContent = `
      #wrusp-rail {{
        position: fixed; top: 0; left: 0; bottom: 0; width: ${{s.width}}px;
        z-index: 2147483647;
        background: ${{c.bg}};
        border-right: 1px solid ${{c.border}};
        display: flex; flex-direction: column; align-items: stretch;
        gap: 8px; padding: 10px 0;
        font-family: system-ui, -apple-system, 'Segoe UI', sans-serif;
        box-sizing: border-box; overflow: hidden;
      }}
      /* Solo se desplaza la lista de cuentas: «+» y Ajustes se quedan a la
         vista por muchas cuentas que haya. */
      #wrusp-rail-list {{
        display: flex; flex-direction: column; gap: 8px;
        flex: 0 1 auto; min-height: 0; overflow-y: auto; overflow-x: hidden;
        padding: 3px 0;
      }}
      #wrusp-rail-list::-webkit-scrollbar {{ width: 0; }}
      .wrusp-item {{
        position: relative; flex: 0 0 auto; display: flex; justify-content: center;
      }}
      /* La cuenta activa lleva una marca en el borde: se reconoce sin color. */
      .wrusp-item.active::before {{
        content: ''; position: absolute; left: 0; top: 8px; bottom: 8px; width: 4px;
        border-radius: 0 3px 3px 0; background: ${{c.text}};
      }}
      .wrusp-btn {{
        position: relative;
        width: 40px; height: 40px; flex: 0 0 40px; border-radius: 50%;
        border: 2px solid transparent; cursor: pointer; display: flex;
        align-items: center; justify-content: center;
        font-size: 14px; font-weight: 700; padding: 0;
        background: ${{c.button}};
        color: ${{c.text}};
        transition: border-color .12s, transform .12s;
      }}
      .wrusp-btn:hover {{ transform: scale(1.06); }}
      .wrusp-btn:focus-visible {{ outline: 2px solid ${{c.text}}; outline-offset: 2px; }}
      .wrusp-badge {{
        position: absolute; top: -3px; right: -3px; min-width: 17px; height: 17px;
        border-radius: 9px; border: 1px solid ${{c.bg}};
        font-size: 10px; line-height: 15px; font-weight: 700;
        padding: 0 4px; box-sizing: border-box;
      }}
      .wrusp-muted {{
        position: absolute; bottom: -4px; right: -4px; width: 16px; height: 16px;
        border-radius: 50%; background: ${{c.bg}}; color: ${{c.text}};
        font-size: 10px; line-height: 16px; text-align: center;
      }}
      .wrusp-sep {{ flex: 1 1 auto; }}
      /* Deja hueco a la barra sin depender del maquetado de WhatsApp: si el
         selector de su raíz cambiara, la barra solo taparía ese margen. */
      html {{ box-sizing: border-box; }}
      body {{ padding-left: ${{s.width}}px !important; box-sizing: border-box !important; }}
      #app {{ left: ${{s.width}}px !important; width: calc(100vw - ${{s.width}}px) !important; }}
    `;
  }}

  // `o`: etiqueta, título (también nombre accesible), acción y, para las
  // cuentas, si es la activa, no leídos, silencio y colores.
  function button(o) {{
    const item = document.createElement('div');
    item.className = 'wrusp-item' + (o.active ? ' active' : '');
    const b = document.createElement('button');
    b.className = 'wrusp-btn';
    b.textContent = o.label;
    b.title = o.title;
    b.setAttribute('aria-label', o.title);
    if (o.active) b.setAttribute('aria-current', 'true');
    b.addEventListener('click', o.onClick);
    if (o.active) b.style.borderColor = o.accent || col().text;
    else if (o.text) b.style.color = o.text;
    if (o.badge) {{
      const n = document.createElement('span');
      n.className = 'wrusp-badge';
      n.setAttribute('aria-hidden', 'true');
      n.textContent = o.badge > 99 ? '99+' : String(o.badge);
      n.style.background = o.accent;
      n.style.color = o.badgeText;
      b.appendChild(n);
    }}
    if (o.muted) {{
      const m = document.createElement('span');
      m.className = 'wrusp-muted';
      m.setAttribute('aria-hidden', 'true');
      m.textContent = '🔕';
      b.appendChild(m);
    }}
    item.appendChild(b);
    return item;
  }}

  function render() {{
    if (!barraEnPagina) return;
    const s = st();
    ensureStyle();
    let rail = document.getElementById('wrusp-rail');
    if (!rail) {{
      rail = document.createElement('div');
      rail.id = 'wrusp-rail';
      rail.setAttribute('role', 'navigation');
      rail.setAttribute('aria-label', 'Cuentas de Wrusp');
      // Cuelga de <html>, no de <body>: WhatsApp reescribe el body al
      // renderizar y se llevaría la barra por delante.
      document.documentElement.appendChild(rail);
    }}
    // La lista se repinta entera; se conserva por dónde iba el desplazamiento
    // y, si el teclado andaba por la barra, en qué botón estaba.
    const previa = document.getElementById('wrusp-rail-list');
    const desplazada = previa ? previa.scrollTop : 0;
    const eraActiva = rail.dataset.activa;
    const enfocado = botonesDeLaBarra().indexOf(document.activeElement);
    rail.replaceChildren();

    const lista = document.createElement('div');
    lista.id = 'wrusp-rail-list';
    let activa = null;
    s.accounts.forEach((acc) => {{
      const item = button({{
        label: acc.initials,
        title: acc.title || acc.name,
        onClick: () => go('switch/' + acc.id),
        active: acc.id === s.active,
        badge: acc.unread,
        muted: acc.muted,
        accent: acc.accent,
        text: acc.text,
        badgeText: acc.badgeText,
      }});
      if (acc.id === s.active) activa = item;
      lista.appendChild(item);
    }});
    rail.appendChild(lista);
    rail.appendChild(button({{ label: '+', title: 'Añadir cuenta  (Ctrl+U)', onClick: () => go('add') }}));
    const sep = document.createElement('div');
    sep.className = 'wrusp-sep';
    rail.appendChild(sep);
    rail.appendChild(button({{
      label: '⚙',
      title: 'Ajustes  (Ctrl+P)',
      onClick: () => go('settings'),
      active: s.active === 'settings',
    }}));

    lista.scrollTop = desplazada;
    // Al cambiar de cuenta —con el teclado, por ejemplo—, la activa se trae a
    // la vista si había quedado fuera.
    rail.dataset.activa = s.active;
    if (activa && eraActiva !== s.active && activa.scrollIntoView) {{
      activa.scrollIntoView({{ block: 'nearest' }});
    }}
    if (enfocado >= 0) {{
      const botones = botonesDeLaBarra();
      const destino = botones[Math.min(enfocado, botones.length - 1)];
      if (destino) destino.focus();
    }}
  }}

  window.__wruspRender = render;

  // ── La barra con el teclado ─────────────────────────────────
  // F6 lleva el foco a la barra, al botón de la vista que se está viendo;
  // dentro, las flechas, Inicio y Fin recorren los botones, Intro abre y
  // Escape —o F6 otra vez— devuelve el foco a donde estaba. Es lo mismo que
  // hace la barra nativa (`rail_gtk`), que recibe la orden `rail`.
  function botonesDeLaBarra() {{
    const rail = document.getElementById('wrusp-rail');
    return rail ? Array.from(rail.querySelectorAll('.wrusp-btn')) : [];
  }}
  let antesDeLaBarra = null;
  // El motor trae a la vista lo que recibe el foco, pero un momento después;
  // aquí se hace en el acto, para que la lista no vaya por detrás del teclado.
  function llevarFoco(boton) {{
    boton.focus();
    if (boton.scrollIntoView) boton.scrollIntoView({{ block: 'nearest' }});
  }}
  function enLaBarra() {{
    return botonesDeLaBarra().includes(document.activeElement);
  }}
  function entrarEnLaBarra() {{
    const botones = botonesDeLaBarra();
    const destino = botones.find((b) => b.getAttribute('aria-current') === 'true') || botones[0];
    if (!destino) return;
    antesDeLaBarra = document.activeElement;
    llevarFoco(destino);
  }}
  function salirDeLaBarra() {{
    const vuelta = antesDeLaBarra;
    antesDeLaBarra = null;
    if (vuelta && vuelta.isConnected && vuelta.focus) vuelta.focus();
    else if (document.activeElement && document.activeElement.blur) document.activeElement.blur();
  }}
  // Devuelve si la tecla era de la barra y ya está atendida.
  function teclaEnLaBarra(ev) {{
    if (ev.ctrlKey || ev.altKey || ev.metaKey) return false;
    const botones = botonesDeLaBarra();
    const aqui = botones.indexOf(document.activeElement);
    if (aqui < 0) return false;
    const ultimo = botones.length - 1;
    let destino;
    switch (ev.key) {{
      case 'ArrowUp': destino = aqui === 0 ? ultimo : aqui - 1; break;
      case 'ArrowDown': destino = aqui === ultimo ? 0 : aqui + 1; break;
      case 'Home': destino = 0; break;
      case 'End': destino = ultimo; break;
      case 'Escape': salirDeLaBarra(); return true;
      default: return false;
    }}
    llevarFoco(botones[destino]);
    return true;
  }}

  // Este script corre ANTES de que exista el documento: en ese instante no hay
  // ni <html>, así que pintar aquí lanzaba un TypeError. Costó verlo, porque la
  // barra aparecía igual —el estado llega después por `eval` y vuelve a
  // pintarla—, pero el fallo dejaba a medias todo lo que va detrás.
  const arrancar = () => {{
    if (!barraEnPagina) return;
    render();
    // WhatsApp es una SPA y puede vaciar el árbol al arrancar; si la barra
    // desaparece, se vuelve a poner.
    new MutationObserver(() => {{
      if (!document.getElementById('wrusp-rail')) render();
    }}).observe(document.documentElement, {{ childList: true }});
  }};

  if (document.documentElement) {{
    arrancar();
  }} else {{
    document.addEventListener('DOMContentLoaded', arrancar, {{ once: true }});
  }}

  // ── Capas a pantalla completa ───────────────────────────────
  function corregirCapas() {{
    const w = st().width;
    const cand = document.querySelectorAll(
      '[data-animate-media-viewer], [data-animate-modal-popup], [data-animate-modal-backdrop], body > [role="dialog"], #app > [role="dialog"], body > div[tabindex="-1"]'
    );
    for (const el of cand) {{
      if (el.dataset.wruspAjustado) continue;
      if (el.id === 'wrusp-rail') continue;
      let cs;
      try {{ cs = getComputedStyle(el); }} catch (e) {{ continue; }}
      if (cs.position !== 'fixed') continue;
      const r = el.getBoundingClientRect();
      if (r.left > 1 || r.width < innerWidth * 0.9 || r.height < innerHeight * 0.85) continue;
      el.dataset.wruspAjustado = '1';
      el.style.setProperty('left', w + 'px', 'important');
      el.style.setProperty('width', 'calc(100vw - ' + w + 'px)', 'important');
    }}
  }}
  let correccionPendiente = 0;
  const programarCorreccion = () => {{
    if (correccionPendiente) return;
    correccionPendiente = setTimeout(() => {{
      correccionPendiente = 0;
      try {{ corregirCapas(); }} catch (e) {{ /* mejor sin corrección que sin barra */ }}
    }}, 100);
  }};
  const vigilarCapas = () => {{
    if (!barraEnPagina || !document.body) return;
    programarCorreccion();
    new MutationObserver(programarCorreccion).observe(document.body, {{
      childList: true,
      subtree: true,
    }});
  }};
  if (document.body) vigilarCapas();
  else document.addEventListener('DOMContentLoaded', vigilarCapas, {{ once: true }});

  // ── Anchura que ve la página ────────────────────────────────
  // WhatsApp coloca sus menús flotantes —el selector de reacciones, el menú
  // de un mensaje— con `WAWebPopoverPosition`: parte del rectángulo del
  // ancla y, si el menú no cabe, lo pega al borde derecho de `innerWidth`.
  // Pero su raíz `#app` empieza donde acaba la barra, 60 px a la derecha, y
  // un menú que WhatsApp cree que cabe justo se sale de `#app` por la
  // derecha y se recorta: el selector de reacciones perdía el «+» de más
  // emojis. Se le da a la página la anchura que de verdad ocupa, que es con
  // la que debe hacer esas cuentas. `100vw` y las consultas de medios no
  // cambian: siguen siendo la ventana entera, como hasta ahora.
  if (barraEnPagina && window.__wruspSelf !== 'settings') {{
    const anchura = Object.getOwnPropertyDescriptor(window, 'innerWidth');
    if (anchura && anchura.get && anchura.configurable) {{
      Object.defineProperty(window, 'innerWidth', {{
        configurable: true,
        enumerable: anchura.enumerable,
        get() {{ return Math.max(0, anchura.get.call(this) - st().width); }},
        set: anchura.set,
      }});
    }}
  }}

  // ── Atajos de teclado ───────────────────────────────────────
  // En `window` y en captura, que es antes que cualquier escuchador de la
  // página. Los de Wrusp son Ctrl y una tecla, sin Alt: en Linux los atajos de
  // WhatsApp llevan Ctrl+Alt (perfil, marcar como no leído, chat siguiente…),
  // y antes la barra se quedaba con ellos porque solo miraba Ctrl (ADR-047).
  // Lo que atiende Wrusp no le llega a WhatsApp: su tabla también tiene
  // Ctrl++ y Ctrl+- para ampliar, y le llegaban a la vez que a Wrusp.
  const atender = (ev, orden) => {{
    ev.preventDefault();
    ev.stopImmediatePropagation();
    go(orden);
  }};
  addEventListener('keydown', (ev) => {{
    if (ev.key === 'F5') {{ ev.preventDefault(); location.reload(); return; }}
    if (ev.key === 'F6' && !ev.ctrlKey && !ev.altKey && !ev.metaKey && !ev.shiftKey) {{
      ev.preventDefault();
      ev.stopImmediatePropagation();
      if (!barraEnPagina) go('rail');
      else if (enLaBarra()) salirDeLaBarra();
      else entrarEnLaBarra();
      return;
    }}
    if (barraEnPagina && teclaEnLaBarra(ev)) {{
      ev.preventDefault();
      ev.stopImmediatePropagation();
      return;
    }}
    if (!(ev.ctrlKey || ev.metaKey) || ev.altKey || ev.isComposing) return;

    if (ev.key === 'Tab' || ev.key === 'PageDown' || ev.key === 'PageUp') {{
      const accs = st().accounts;
      if (accs.length > 1 && (ev.key === 'Tab' || !ev.shiftKey)) {{
        const currentIdx = accs.findIndex((a) => a.id === st().active);
        let nextIdx;
        if (ev.shiftKey || ev.key === 'PageUp') {{
          nextIdx = currentIdx <= 0 ? accs.length - 1 : currentIdx - 1;
        }} else {{
          nextIdx = currentIdx < 0 ? 0 : (currentIdx + 1) % accs.length;
        }}
        atender(ev, 'switch/' + accs[nextIdx].id);
      }}
      return;
    }}

    // El zoom admite Mayús: en muchos teclados «+» sale con ella.
    switch (ev.key) {{
      case '+': case '=': atender(ev, 'zoom/in'); return;
      case '-': case '_': atender(ev, 'zoom/out'); return;
      case '0': if (!ev.shiftKey) atender(ev, 'zoom/reset'); return;
    }}
    if (ev.shiftKey) return;

    if (ev.key >= '1' && ev.key <= '9') {{
      const acc = st().accounts[Number(ev.key) - 1];
      if (acc) atender(ev, 'switch/' + acc.id);
      return;
    }}
    switch (ev.key.toLowerCase()) {{
      case 'p': atender(ev, 'settings'); break;
      case 'u': atender(ev, 'add'); break;
      case 'w': atender(ev, 'hide'); break;
      case 'q': atender(ev, 'quit'); break;
    }}
  }}, true);

  // ── Notificaciones ──────────────────────────────────────────
  // Las notificaciones **no** se interceptan aquí: las entrega WebKit por su
  // señal nativa, que cubre tanto las que nacen en la página como las del
  // service worker (la vía real de WhatsApp, a la que este script no llega).
  // Lo único que hace falta desde JavaScript es que la página crea que tiene
  // permiso, para que no se quede esperando a pedirlo.
  // El permiso no se puede falsear (`Notification.permission` es de solo
  // lectura) y, sin permiso real, WebKit descarta la notificación antes de
  // entregárnosla. Además
  // **exige un gesto del usuario**: pedirlo al cargar
  // devuelve «denied» sin llegar siquiera a consultar a la aplicación. Por eso
  // se pide en la primera interacción real; Rust lo concede sin preguntar, así
  // que el usuario no ve ningún diálogo.
  if (window.__wruspSelf !== 'settings' && window.Notification) {{
    const quitar = () => {{
      document.removeEventListener('click', pedirPermiso, true);
      document.removeEventListener('keydown', pedirPermiso, true);
    }};
    const pedirPermiso = () => {{
      try {{
        if (Notification.permission !== 'default') {{ quitar(); return; }}
        const r = Notification.requestPermission();
        if (r && r.then) {{
          r.then(() => {{ if (Notification.permission !== 'default') quitar(); }});
        }}
      }} catch (e) {{ quitar(); }}
    }};
    if (Notification.permission === 'default') {{
      document.addEventListener('click', pedirPermiso, true);
      document.addEventListener('keydown', pedirPermiso, true);
    }}
  }}

  // ── Contador de no leídos ───────────────────────────────────
  // WhatsApp Web antepone «(3)» al título del documento. Solo se avisa a Rust
  // cuando el número cambia, así que el canal se usa muy de vez en cuando.
  if (window.__wruspSelf !== 'settings') {{
    let last = -1;
    const report = () => {{
      const m = /^\(?(\d+)\)/.exec(document.title || '');
      const n = m ? Number(m[1]) : 0;
      if (n === last) return;
      last = n;
      // Pinta ya la insignia propia; Rust confirmará el estado global después.
      const s = window.__wruspState;
      const mine = s && s.accounts.find((a) => a.id === window.__wruspSelf);
      if (mine) {{ mine.unread = n; render(); }}
      go('unread/' + window.__wruspSelf + '/' + n);
    }};
    // Este script corre ANTES de que se analice el HTML, así que aquí todavía
    // no existe <title>: hay que engancharse cuando aparezca (y de nuevo si la
    // SPA lo reemplaza). El sondeo es la red de seguridad.
    let observed = null;
    const attach = () => {{
      const node = document.querySelector('title');
      if (node && node !== observed) {{
        observed = node;
        new MutationObserver(report).observe(node, {{
          childList: true,
          characterData: true,
          subtree: true,
        }});
      }}
    }};
    const tick = () => {{ attach(); report(); }};
    document.addEventListener('DOMContentLoaded', tick);
    setInterval(tick, 1500);
  }}
}})();"#,
        own = own
    )
}

#[cfg(test)]
mod tests {
    use super::{account_title, button_text, contrast, initials, labels, text_on};

    #[test]
    fn las_iniciales_no_parten_un_emoji() {
        assert_eq!(initials("😃 Trabajo"), "😃T");
        assert_eq!(initials("trabajo"), "T");
        assert_eq!(initials("mi casa nueva"), "MC");
        assert_eq!(initials("   "), "?");
        assert_eq!(initials("ñandú"), "Ñ");
        // Una familia unida con ZWJ, una bandera y un tono de piel son un
        // solo símbolo cada uno.
        assert_eq!(initials("👨‍👩‍👧 Familia"), "👨‍👩‍👧F");
        assert_eq!(initials("🇪🇸 España"), "🇪🇸E");
        assert_eq!(initials("👍🏽 ok"), "👍🏽O");
        // Una letra con su acento combinante, y una tecla.
        assert_eq!(initials("e\u{301}xito"), "E\u{301}");
        assert_eq!(initials("1\u{FE0F}\u{20E3} uno"), "1\u{FE0F}\u{20E3}U");
        // Un ZWJ suelto al final no se lleva nada por delante.
        assert_eq!(initials("a\u{200D}"), "A");
    }

    #[test]
    fn dos_cuentas_con_las_mismas_iniciales_se_distinguen() {
        assert_eq!(labels(&["Trabajo", "Tienda", "Casa"]), ["Tr", "Ti", "C"]);
        // Ni con dos letras: llevan su número de orden.
        assert_eq!(
            labels(&["Juan Pérez", "Julia Pons", "Otra"]),
            ["JP¹", "JP²", "O"]
        );
        // «Tr» ya es de otra: no se le da a nadie más.
        assert_eq!(labels(&["T R", "Trabajo", "Tren"]), ["TR", "T¹", "T²"]);
        assert_eq!(labels(&["Personal", "Trabajo"]), ["P", "T"]);
        assert!(labels(&[]).is_empty());
    }

    #[test]
    fn el_numero_de_la_insignia_se_lee_sobre_cualquier_color() {
        // Blanco sobre el verde de WhatsApp no llega a 2:1; negro pasa de 10.
        assert!(contrast("#ffffff", "#25d366") < 2.1);
        assert_eq!(text_on("#25d366"), "#000000");
        assert_eq!(text_on("#ffe600"), "#000000");
        assert_eq!(text_on("#1a237e"), "#ffffff");
        for fondo in ["#25d366", "#ffe600", "#1a237e", "#d32f2f", "#808080"] {
            assert!(
                contrast(text_on(fondo), fondo) >= 4.5,
                "poco contraste sobre {fondo}"
            );
        }
        assert!((contrast("#000000", "#ffffff") - 21.0).abs() < 0.01);
        // Lo que no es un color no se da por legible.
        assert_eq!(contrast("rojo", "#ffffff"), 1.0);
        assert_eq!(contrast("#ñññññ", "#ffffff"), 1.0);
    }

    #[test]
    fn el_color_de_la_cuenta_solo_va_en_las_iniciales_si_se_lee() {
        // Amarillo sobre el botón blanco del tema claro no se lee: va el texto
        // del tema. Sobre el botón oscuro, sí.
        assert_eq!(button_text(Some("#ffe600"), false), "#333333");
        assert_eq!(button_text(Some("#ffe600"), true), "#ffe600");
        assert_eq!(button_text(Some("#1a237e"), false), "#1a237e");
        assert_eq!(button_text(None, true), "#25d366");
    }

    #[test]
    fn el_nombre_accesible_dice_silencio_y_no_leidos() {
        assert_eq!(account_title("Trabajo", false, 0, 0), "Trabajo  (Ctrl+1)");
        assert_eq!(
            account_title("Trabajo", true, 3, 1),
            "Trabajo, silenciada, 3 mensajes sin leer  (Ctrl+2)"
        );
        assert_eq!(
            account_title("Casa", false, 1, 11),
            "Casa, 1 mensaje sin leer"
        );
    }
}
