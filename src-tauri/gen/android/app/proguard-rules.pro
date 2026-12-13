# Add project specific ProGuard rules here.
# You can control the set of applied configuration files using the
# proguardFiles setting in build.gradle.
#
# For more details, see
#   http://developer.android.com/guide/developing/tools/proguard.html

# If your project uses WebView with JS, uncomment the following
# and specify the fully qualified class name to the JavaScript interface
# class:
#-keepclassmembers class fqcn.of.javascript.interface.for.webview {
#   public *;
#}

# Uncomment this to preserve the line number information for
# debugging stack traces.
#-keepattributes SourceFile,LineNumberTable

# If you keep the line number information, uncomment this to
# hide the original source file name.
#-renamesourcefileattribute SourceFile
# Alpaga : marges système lues par la page (window.AlpagaAndroid).
-keepclassmembers class fr.gouv.social.alpaga.MainActivity$InsetsBridge {
   @android.webkit.JavascriptInterface public <methods>;
}

# rustls-platform-verifier : appelé depuis Rust par JNI, invisible pour ProGuard.
-keep, includedescriptorclasses class org.rustls.platformverifier.** { *; }

# Alpaga : chiffrement de la session, appelé depuis Rust par JNI.
-keep class fr.gouv.social.alpaga.SessionCipher { public static <methods>; }
