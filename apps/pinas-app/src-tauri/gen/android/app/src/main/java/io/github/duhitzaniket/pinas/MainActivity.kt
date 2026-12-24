package io.github.duhitzaniket.pinas

import android.content.Context
import android.content.Intent
import android.net.wifi.WifiManager
import android.net.wifi.WifiNetworkSuggestion
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.system.Os
import android.util.Base64
import android.util.Log
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.activity.enableEdgeToEdge
import androidx.core.view.WindowInsetsControllerCompat
import java.security.KeyStore
import java.security.SecureRandom
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

class MainActivity : TauriActivity() {
  private var multicastLock: WifiManager.MulticastLock? = null

  override fun onCreate(savedInstanceState: Bundle?) {
    ensureVaultKeyInEnv()
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
  }

  override fun onWebViewCreate(webView: WebView) {
    super.onWebViewCreate(webView)
    try {
      webView.addJavascriptInterface(PinasAndroidBridge(), "__PINAS_ANDROID__")
    } catch (e: Exception) {
      Log.w(TAG, "Failed to register JS bridge", e)
    }
  }

  override fun onResume() {
    super.onResume()
    acquireMulticastLock()
  }

  override fun onPause() {
    releaseMulticastLock()
    super.onPause()
  }

  override fun onDestroy() {
    releaseMulticastLock()
    super.onDestroy()
  }

  private fun acquireMulticastLock() {
    try {
      if (multicastLock == null) {
        val wm = applicationContext.getSystemService(Context.WIFI_SERVICE) as? WifiManager
        multicastLock = wm?.createMulticastLock("pinas-mdns")?.apply {
          setReferenceCounted(false)
        }
      }
      if (multicastLock?.isHeld == false) {
        multicastLock?.acquire()
      }
    } catch (e: Exception) {
      Log.w(TAG, "Unable to acquire MulticastLock", e)
    }
  }

  private fun releaseMulticastLock() {
    try {
      if (multicastLock?.isHeld == true) {
        multicastLock?.release()
      }
    } catch (e: Exception) {
      Log.w(TAG, "Unable to release MulticastLock", e)
    }
  }

  /**
   * Unwrap (or generate and wrap) a 32-byte AES master key using Android Keystore
   * and inject it into the process environment for Rust's EncryptedFileVault.
   * The plaintext master key is never written to flash storage.
   */
  private fun ensureVaultKeyInEnv() {
    try {
      val ks = KeyStore.getInstance(KEYSTORE_PROVIDER).apply { load(null) }
      val wrappingKey = (ks.getKey(KEY_ALIAS, null) as? SecretKey) ?: generateWrappingKey()
      val prefs = getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
      val savedB64 = prefs.getString(PREF_WRAPPED_KEY, null)

      val rawKey = if (savedB64 != null) {
        val blob = Base64.decode(savedB64, Base64.NO_WRAP)
        val iv = blob.copyOfRange(0, GCM_IV_LEN)
        val ct = blob.copyOfRange(GCM_IV_LEN, blob.size)
        val cipher = Cipher.getInstance(AES_GCM_TRANSFORM)
        cipher.init(Cipher.DECRYPT_MODE, wrappingKey, GCMParameterSpec(128, iv))
        cipher.doFinal(ct)
      } else {
        val fresh = ByteArray(32)
        SecureRandom().nextBytes(fresh)
        val cipher = Cipher.getInstance(AES_GCM_TRANSFORM)
        cipher.init(Cipher.ENCRYPT_MODE, wrappingKey)
        val ct = cipher.doFinal(fresh)
        val blob = cipher.iv + ct
        prefs.edit().putString(PREF_WRAPPED_KEY, Base64.encodeToString(blob, Base64.NO_WRAP)).apply()
        fresh
      }

      val keyB64 = Base64.encodeToString(rawKey, Base64.NO_WRAP)
      Os.setenv(ENV_VAULT_KEY, keyB64, true)
      rawKey.fill(0)
    } catch (e: Exception) {
      Log.w(TAG, "Android Keystore vault key setup failed", e)
    }
  }

  private fun generateWrappingKey(): SecretKey {
    val gen = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE_PROVIDER)
    val spec = KeyGenParameterSpec.Builder(
      KEY_ALIAS,
      KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT
    )
      .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
      .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
      .setKeySize(256)
      .build()
    gen.init(spec)
    return gen.generateKey()
  }

  inner class PinasAndroidBridge {
    @JavascriptInterface
    fun setSystemBarTheme(isDark: Boolean) {
      runOnUiThread {
        try {
          val controller = WindowInsetsControllerCompat(window, window.decorView)
          controller.isAppearanceLightStatusBars = !isDark
          controller.isAppearanceLightNavigationBars = !isDark
        } catch (e: Exception) {
          Log.w(TAG, "Failed to update system bar appearance", e)
        }
      }
    }

    @JavascriptInterface
    fun openWifiSettings() {
      runOnUiThread {
        try {
          val intent = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            Intent(Settings.Panel.ACTION_INTERNET_CONNECTIVITY)
          } else {
            Intent(Settings.ACTION_WIFI_SETTINGS)
          }
          startActivity(intent)
        } catch (e: Exception) {
          Log.w(TAG, "Failed to open Wi-Fi settings", e)
        }
      }
    }

    @JavascriptInterface
    fun suggestHotspot(ssid: String, passphrase: String): String {
      if (ssid.isBlank()) {
        return "SSID is required"
      }
      if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) {
        openWifiSettings()
        return "Connect to $ssid in Wi-Fi settings"
      }
      return try {
        val builder = WifiNetworkSuggestion.Builder().setSsid(ssid.trim())
        if (passphrase.isNotEmpty()) {
          builder.setWpa2Passphrase(passphrase)
        }
        val wm = applicationContext.getSystemService(Context.WIFI_SERVICE) as? WifiManager
          ?: return "Wi-Fi manager unavailable"
        val status = wm.addNetworkSuggestions(listOf(builder.build()))
        openWifiSettings()
        if (status == WifiManager.STATUS_NETWORK_SUGGESTIONS_SUCCESS) {
          "ok"
        } else {
          "Suggestion status $status — select $ssid in Wi-Fi panel"
        }
      } catch (e: Exception) {
        Log.w(TAG, "Hotspot suggestion failed", e)
        openWifiSettings()
        e.message ?: "Failed to suggest hotspot"
      }
    }
  }

  companion object {
    private const val TAG = "PiNAS"
    private const val KEYSTORE_PROVIDER = "AndroidKeyStore"
    private const val KEY_ALIAS = "pinas_vault_master_v1"
    private const val PREFS_NAME = "pinas_keystore_v1"
    private const val PREF_WRAPPED_KEY = "wrapped_master_key"
    private const val AES_GCM_TRANSFORM = "AES/GCM/NoPadding"
    private const val GCM_IV_LEN = 12
    private const val ENV_VAULT_KEY = "PINAS_ANDROID_VAULT_KEY"
  }
}
