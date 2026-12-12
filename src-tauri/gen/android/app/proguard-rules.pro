# Preserve reflection-invoked Tauri Android plugins, @InvokeArg models, and callbacks under R8
-keep class app.tauri.** { *; }
-keepattributes *Annotation*,Signature,InnerClasses,EnclosingMethod

-keep @app.tauri.annotation.TauriPlugin class * { *; }
-keep @app.tauri.annotation.InvokeArg class * { *; }
-keepclassmembers class * {
    @app.tauri.annotation.Command <methods>;
    @app.tauri.annotation.PermissionCallback <methods>;
    @app.tauri.annotation.ActivityCallback <methods>;
}

-keep class app.tauri.barcodescanner.** { *; }
-keep class app.tauri.notification.** { *; }
-keep class app.salo.tracker.** { *; }

# R8 Full Mode (AGP 9+): preserve ML Kit & Firebase ComponentRegistrar constructors and methods.
# firebase-components:16.1.0 omits `<init>()` in its consumer rule, causing R8 to strip constructors
# from BarcodeRegistrar, CommonComponentRegistrar, and VisionCommonRegistrar and crash ML Kit.
-keep interface com.google.firebase.components.ComponentRegistrar { *; }
-keep class * implements com.google.firebase.components.ComponentRegistrar {
    <init>();
    *;
}
-keep class com.google.mlkit.** { *; }
-keep class com.google.android.gms.internal.mlkit_vision_barcode.** { *; }
-keep class com.google.android.gms.internal.mlkit_common.** { *; }
-keep class com.google.android.gms.vision.** { *; }

# R8 Full Mode: preserve Jackson serialization/deserialization used by Tauri PluginManager
-dontwarn com.fasterxml.jackson.databind.**
-keep class com.fasterxml.jackson.** { *; }

# R8 Full Mode: preserve @Keep / @KeepName classes and their constructors
-keep @androidx.annotation.Keep class * { *; }
-keep @com.google.android.gms.common.annotation.KeepName class * { *; }
