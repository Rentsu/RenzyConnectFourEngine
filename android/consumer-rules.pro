# JNI uses conventional symbol names, so preserve the class and native methods.
-keep class com.renzy.connectfour.RenzyConnectFourEngine {
    native <methods>;
}
