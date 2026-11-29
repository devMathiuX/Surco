# JNA y los enlaces de UniFFI se llaman por reflexión desde código nativo.
-keep class com.sun.jna.** { *; }
-keepclassmembers class * extends com.sun.jna.** { public *; }
-keep class io.github.devmathiux.surco.core.** { *; }
-dontwarn java.awt.**
