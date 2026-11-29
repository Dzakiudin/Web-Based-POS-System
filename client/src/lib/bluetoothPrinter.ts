import { Capacitor, registerPlugin } from '@capacitor/core';
import { getCachedStoreSettings, type StoreSettings } from './storeSettings';

export interface BluetoothDeviceInfo {
    name: string;
    address: string;
}

export interface BluetoothPrinterConfig {
    enabled: boolean;
    deviceName: string;
    deviceAddress: string;
    autoPrint: boolean;
}

interface BluetoothPrinterPlugin {
    isAvailable(): Promise<{ supported: boolean; enabled: boolean; hasPermission: boolean }>;
    requestBluetoothPermissions(): Promise<{ requested: boolean; hasPermission: boolean }>;
    listBondedDevices(): Promise<{ devices: BluetoothDeviceInfo[] }>;
    printRaw(options: { address: string; base64Data: string }): Promise<{ success: boolean; bytesSent: number }>;
}

const BluetoothPrinter = registerPlugin<BluetoothPrinterPlugin>('BluetoothPrinter');

const BT_STORAGE_KEY = 'pos_bluetooth_printer_cfg_v1';

export const DEFAULT_BT_CONFIG: BluetoothPrinterConfig = {
    enabled: false,
    deviceName: '',
    deviceAddress: '',
    autoPrint: false,
};

export const isAndroidNative = (): boolean =>
    Capacitor.isNativePlatform() && Capacitor.getPlatform() === 'android';

export const getBluetoothPrinterConfig = (): BluetoothPrinterConfig => {
    try {
        const raw = localStorage.getItem(BT_STORAGE_KEY);
        if (!raw) return DEFAULT_BT_CONFIG;
        const parsed = JSON.parse(raw);
        return {
            enabled: Boolean(parsed?.enabled),
            deviceName: typeof parsed?.deviceName === 'string' ? parsed.deviceName : '',
            deviceAddress: typeof parsed?.deviceAddress === 'string' ? parsed.deviceAddress : '',
            autoPrint: Boolean(parsed?.autoPrint),
        };
    } catch {
        return DEFAULT_BT_CONFIG;
    }
};

export const saveBluetoothPrinterConfig = (cfg: BluetoothPrinterConfig): void => {
    try {
        localStorage.setItem(BT_STORAGE_KEY, JSON.stringify(cfg));
    } catch {
        // ignore storage errors
    }
};

export const checkBluetoothStatus = async () => {
    if (!isAndroidNative()) {
        return { supported: false, enabled: false, hasPermission: false };
    }
    return BluetoothPrinter.isAvailable();
};

export const requestBluetoothAccess = async () => {
    if (!isAndroidNative()) {
        return { requested: false, hasPermission: false };
    }
    return BluetoothPrinter.requestBluetoothPermissions();
};

export const scanPairedBluetoothPrinters = async (): Promise<BluetoothDeviceInfo[]> => {
    if (!isAndroidNative()) {
        throw new Error('Printer Bluetooth native hanya tersedia di aplikasi Android APK');
    }
    await BluetoothPrinter.requestBluetoothPermissions();
    const res = await BluetoothPrinter.listBondedDevices();
    return Array.isArray(res?.devices) ? res.devices : [];
};

// --- ESC/POS Binary Encoder ---
const ESC = 0x1b;
const GS = 0x1d;

function sanitizeAscii(text: string): string {
    return String(text || '')
        .replace(/[–—]/g, '-')
        .replace(/[“”]/g, '"')
        .replace(/[‘’]/g, "'")
        .replace(/[^\x20-\x7E\n]/g, ' ');
}

function bytesToBase64(bytes: Uint8Array): string {
    let bin = '';
    for (let i = 0; i < bytes.length; i++) {
        bin += String.fromCharCode(bytes[i]);
    }
    return btoa(bin);
}

class EscPosBuilder {
    private chunks: number[] = [];
    private cols: number;

    constructor(paperWidth: '58mm' | '80mm') {
        this.cols = paperWidth === '58mm' ? 32 : 48;
        // Initialize printer ESC @
        this.chunks.push(ESC, 0x40);
    }

    align(mode: 'left' | 'center' | 'right') {
        const n = mode === 'center' ? 1 : mode === 'right' ? 2 : 0;
        this.chunks.push(ESC, 0x61, n);
        return this;
    }

    bold(on: boolean) {
        this.chunks.push(ESC, 0x45, on ? 1 : 0);
        return this;
    }

    doubleHeight(on: boolean) {
        this.chunks.push(ESC, 0x21, on ? 0x10 : 0x00);
        return this;
    }

    text(str: string) {
        const clean = sanitizeAscii(str);
        for (let i = 0; i < clean.length; i++) {
            this.chunks.push(clean.charCodeAt(i) & 0xff);
        }
        return this;
    }

    line(str = '') {
        this.text(str);
        this.chunks.push(0x0a);
        return this;
    }

    divider(ch = '-') {
        return this.line(ch.repeat(this.cols));
    }

    row(left: string, right: string) {
        const l = sanitizeAscii(left);
        const r = sanitizeAscii(right);
        const maxLeft = Math.max(1, this.cols - r.length - 1);
        const trimmedLeft = l.length > maxLeft ? l.slice(0, maxLeft) : l;
        const spaces = Math.max(1, this.cols - trimmedLeft.length - r.length);
        return this.line(trimmedLeft + ' '.repeat(spaces) + r);
    }

    feed(lines = 3) {
        for (let i = 0; i < lines; i++) {
            this.chunks.push(0x0a);
        }
        return this;
    }

    cut() {
        // Partial paper cut GS V 66 0
        this.chunks.push(GS, 0x56, 66, 0x00);
        return this;
    }

    toBase64(): string {
        return bytesToBase64(new Uint8Array(this.chunks));
    }
}

const fmtRp = (v: number): string => `Rp ${Math.round(Number(v) || 0).toLocaleString('id-ID')}`;

export const buildEscPosReceiptBase64 = (sale: any, customSettings?: StoreSettings): string => {
    const store = customSettings || getCachedStoreSettings();
    const b = new EscPosBuilder(store.paperWidth === '58mm' ? '58mm' : '80mm');

    const receiptDate = sale.date
        ? new Date(sale.date).toLocaleString('id-ID')
        : new Date().toLocaleString('id-ID');

    const items = sale.items
        ? sale.items.map((it: any) => ({
              name: it.name,
              quantity: Number(it.quantity),
              price: Number(it.price),
              discount: Number(it.discount ?? it.discountAmount ?? 0),
              subtotal: Number(
                  it.subtotal ??
                      Number(it.price) * Number(it.quantity) - Number(it.discount ?? it.discountAmount ?? 0)
              ),
          }))
        : sale.details
        ? sale.details.map((d: any) => ({
              name: d.product?.name || `Produk #${d.productId}`,
              quantity: Number(d.quantity),
              price: Number(d.unitPrice || d.price || Number(d.subtotal) / Math.max(1, Number(d.quantity))),
              discount: Number(d.discountAmount ?? d.discount ?? 0),
              subtotal: Number(d.subtotal),
          }))
        : [];

    const itemsDiscountSum = items.reduce((s: number, it: any) => s + Number(it.discount || 0), 0);
    const receiptGross = Number(sale.totalPrice || sale.finalPrice || 0) + itemsDiscountSum;
    const paymentMethod = sale.method || sale.payments?.[0]?.method || 'CASH';
    const paidAmount = Number(sale.paid || sale.payments?.[0]?.amount || sale.finalPrice || 0);
    const changeAmount = Number(sale.change || sale.payments?.[0]?.change || 0);

    b.align('center')
        .bold(true)
        .doubleHeight(true)
        .line(store.storeName || 'TOKO AZNUN')
        .doubleHeight(false)
        .bold(false);

    if (store.address) b.line(store.address);
    if (store.phone) b.line(`Telp: ${store.phone}`);

    b.align('left')
        .divider('=')
        .row('No. Struk:', String(sale.receiptNumber || '-'))
        .row('Waktu:', receiptDate)
        .row('Kasir:', String(sale.user?.name || 'Kasir Utama'))
        .row('Pelanggan:', String(sale.customer?.name || 'Umum'))
        .row('Metode:', String(paymentMethod))
        .divider('-');

    for (const it of items) {
        b.bold(true).line(it.name).bold(false);
        b.row(`${it.quantity} x ${fmtRp(it.price)}`, fmtRp(it.subtotal));
        if (it.discount > 0) {
            b.row('  Diskon:', `-${fmtRp(it.discount)}`);
        }
    }

    b.divider('-').row('Subtotal:', fmtRp(receiptGross));
    if (itemsDiscountSum > 0) b.row('Diskon Produk:', `-${fmtRp(itemsDiscountSum)}`);
    if (Number(sale.discountAmount || 0) > 0) b.row('Diskon Promo:', `-${fmtRp(Number(sale.discountAmount))}`);
    if (Number(sale.taxAmount || 0) > 0) b.row('PPN:', fmtRp(Number(sale.taxAmount)));
    if (Number(sale.serviceChargeAmount || 0) > 0) b.row('Layanan:', fmtRp(Number(sale.serviceChargeAmount)));

    b.divider('=')
        .bold(true)
        .row('TOTAL:', fmtRp(Number(sale.finalPrice || 0)))
        .bold(false)
        .row('Bayar:', fmtRp(paidAmount))
        .bold(true)
        .row('Kembali:', fmtRp(changeAmount))
        .bold(false)
        .divider('=')
        .align('center');

    if (store.footerLine1) b.line(store.footerLine1);
    if (store.footerLine2) b.line(store.footerLine2);

    b.feed(4).cut();
    return b.toBase64();
};

export const printReceiptViaBluetooth = async (sale: any, customSettings?: StoreSettings): Promise<boolean> => {
    if (!isAndroidNative()) return false;
    const cfg = getBluetoothPrinterConfig();
    if (!cfg.enabled || !cfg.deviceAddress) return false;

    const base64Data = buildEscPosReceiptBase64(sale, customSettings);
    const res = await BluetoothPrinter.printRaw({
        address: cfg.deviceAddress,
        base64Data,
    });
    return Boolean(res?.success);
};

export const testPrintBluetoothPrinter = async (address?: string): Promise<void> => {
    if (!isAndroidNative()) {
        throw new Error('Tes cetak Bluetooth langsung hanya berjalan di aplikasi Android APK');
    }
    const cfg = getBluetoothPrinterConfig();
    const targetAddr = address || cfg.deviceAddress;
    if (!targetAddr) {
        throw new Error('Pilih printer Bluetooth terlebih dahulu');
    }

    const store = getCachedStoreSettings();
    const b = new EscPosBuilder(store.paperWidth === '58mm' ? '58mm' : '80mm');
    b.align('center')
        .bold(true)
        .doubleHeight(true)
        .line(store.storeName || 'TOKO AZNUN')
        .doubleHeight(false)
        .bold(false)
        .divider('=')
        .line('TES CETAK PRINTER BLUETOOTH')
        .line(`Lebar Kertas: ${store.paperWidth}`)
        .line(new Date().toLocaleString('id-ID'))
        .divider('-')
        .line('Koneksi ESC/POS Berhasil!')
        .feed(4)
        .cut();

    await BluetoothPrinter.printRaw({
        address: targetAddr,
        base64Data: b.toBase64(),
    });
};
