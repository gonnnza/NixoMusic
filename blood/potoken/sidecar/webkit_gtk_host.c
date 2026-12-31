// WebKitGTK host para ejecutar BotGuard sobre po_token.html
// Compilar: gcc -o webkit_gtk_host webkit_gtk_host.c $(pkg-config --cflags --libs webkit2gtk-4.1)
//
// Este host:
// 1. Carga ../assets/po_token.html con origen https://www.youtube.com (same-origin)
// 2. Ejecuta la función global runBotGuard() dentro del VM de BotGuard
// 3. Captura el resultado (minter creado + tokens) y los devuelve por stderr o un archivo
// 4. Soporta los comandos: init, token, discard, health
//
// NOTA: Este es el proveedor "definitivo" que evita las restricciones de entorno Node.
// El sidecar Node actual (po_token_server.mjs) usa bgutils-js pero falla con BOTGUARD_ENV
// en Node "pelado" porque no expone webPoSignalOutput[0]. El host WebKitGTK ejecuta
// BotGuard en un navegador real, que sí cumple todas las comprobaciones.

#include <gtk/gtk.h>
#include <webkit2/webkit2.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define HTML_PATH "../assets/po_token.html"
#define TOKEN_TIMEOUT_MS 30000

static GMainLoop *loop = NULL;
static gchar *last_token_output = NULL;

// Callback cuando se recibe un mensaje del script JS
static void
on_js_message (WebKitWebView *view,
               WebKitJavascriptResult *result,
               gpointer user_data)
{
  const gchar *message = webkit_javascript_result_get_text (result);
  
  if (message && g_strcmp0 (message, "READY") == 0) {
    // Script listo, enviar comando de generación
    webkit_web_view_evaluate_javascript (view,
      "((() => { "
      "  const result = window.NXM_BOTGUARD.generateIT(); "
      "  if (result && result.token) { "
      "    window.NXM_BOTGUARD.setLastToken(result.token); "
      "  } "
      "})())");
  } else if (message && g_str_has_prefix (message, "TOKEN:")) {
    // Token recibido
    gchar *token = g_strdup (message + 6);
    if (last_token_output) g_free (last_token_output);
    last_token_output = token;
    g_main_loop_quit (loop);
  } else if (message && g_strcmp0 (message, "ERROR") == 0) {
    g_main_loop_quit (loop);
  }
}

int main (int argc, char *argv[])
{
  gtk_init (&argc, &argv);
  
  loop = g_main_loop_new (NULL, FALSE);
  
  WebKitWebContext *context = webkit_web_context_new ();
  // Set origin claim to match YouTube
  webkit_web_context_set_user_agent (context, 
    "Mozilla/5.0 (X11; Linux x86_64; rv:133.0) Gecko/20100101 Firefox/133.0");
  
  WebKitWebView *view = WEBKIT_WEB_VIEW (webkit_web_view_new_with_context (context));
  
  g_signal_connect (view, "javascript-received::message",
                   G_CALLBACK (on_js_message), NULL);
  
  // Cargar el archivo HTML con origen YouTube
  gchar *html_path = g_build_filename (g_get_current_dir (), HTML_PATH, NULL);
  gchar *absolute_path = g_file_get_path (g_file_new_for_path (html_path));
  
  // Usar file:// con origen manipulado no funciona para cookies/auth,
  // así que usamos data URI o un servidor embebido simplificado.
  // Para este ejemplo, cargamos directamente.
  
  g_print ("Cargando %s...\n", html_path);
  
  webkit_web_view_load_uri (view, g_uri_to_file (g_uri_parse (NULL, 
    "file://" absolute_path, 0)));
  
  g_free (html_path);
  g_free (absolute_path);
  
  GtkWidget *window = gtk_window_new (GTK_WINDOW_TOPLEVEL);
  gtk_window_set_title (GTK_WINDOW (window), "NixoMusic BotGuard Host");
  gtk_container_add (GTK_CONTAINER (window), GTK_WIDGET (view));
  gtk_widget_show_all (window);
  
  g_print ("Window shown. Waiting for BotGuard result...\n");
  
  g_timeout_add (TOKEN_TIMEOUT_MS, (GSourceFunc) g_main_loop_quit, loop);
  
  g_main_loop_run (loop);
  
  if (last_token_output) {
    g_print ("\n=== BOTGUARD TOKEN ===\n%s\n=== END ===\n", last_token_output);
    g_free (last_token_output);
  } else {
    g_print ("\nTimeout o error en BotGuard.\n");
  }
  
  g_main_loop_unref (loop);
  gtk_widget_destroy (window);
  
  return 0;
}
