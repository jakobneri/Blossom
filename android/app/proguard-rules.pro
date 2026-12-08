# kotlinx.serialization: generierte Serializer behalten
-keepattributes *Annotation*, InnerClasses
-keepclassmembers @kotlinx.serialization.Serializable class com.n3ri.blossom.** {
    *** Companion;
    kotlinx.serialization.KSerializer serializer(...);
}
-keepclasseswithmembers class com.n3ri.blossom.** {
    kotlinx.serialization.KSerializer serializer(...);
}
# Ktor zieht optional SLF4J an; auf Android nicht vorhanden.
-dontwarn org.slf4j.**
-dontwarn java.lang.management.**
