# WebView-Brücke (WebScreen): Methoden der JS-Schnittstelle behalten
-keepclassmembers class * {
    @android.webkit.JavascriptInterface <methods>;
}
