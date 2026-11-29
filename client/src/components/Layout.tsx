import { useState, useEffect } from 'react';
import { Outlet, useLocation, useNavigate } from 'react-router-dom';
import SafeImage from './SafeImage';
import {
    Store,
    Bell,
    LogOut,
    AlertTriangle,
    ArrowRight,
    Search,
    PanelLeftClose,
    PanelLeftOpen,
    KeyRound,
    ChevronDown,
    Package,
    Tags,
    Warehouse,
    Ticket,
    Percent,
    Wallet,
    Users,
    UserCog,
    BarChart3,
    ShieldCheck,
    Sparkles,
    Settings,
    X,
    Truck,
    HandCoins,
    Receipt,
} from 'lucide-react';
import { AppShell } from '@astryxdesign/core/AppShell';
import { SideNav } from '@astryxdesign/core/SideNav';
import { TopNav } from '@astryxdesign/core/TopNav';
import { Drawer } from '@astryxdesign/core/Drawer';
import { BottomSheet } from '@astryxdesign/core/BottomSheet';
import { DropdownMenu, DropdownMenuItem, DropdownMenuDivider } from '@astryxdesign/core/DropdownMenu';
import { Button } from '@astryxdesign/core/Button';
import { IconButton } from '@astryxdesign/core/IconButton';
import { Avatar } from '@astryxdesign/core/Avatar';
import { Badge } from '@astryxdesign/core/Badge';
import { HStack } from '@astryxdesign/core/HStack';
import { VStack } from '@astryxdesign/core/VStack';
import { Text } from '@astryxdesign/core/Text';
import { Heading } from '@astryxdesign/core/Heading';
import { Card } from '@astryxdesign/core/Card';
import { Divider } from '@astryxdesign/core/Divider';
import { EmptyState } from '@astryxdesign/core/EmptyState';
import { TextInput } from '@astryxdesign/core/TextInput';
import { useMediaQuery } from '@astryxdesign/core/hooks';
import { NavMenuContent } from './Sidebar';
import BottomNavBar from './BottomNavBar';
import Modal from './Modal';
import { useToast } from './Toast';
import { AppUpdateModal, triggerAppUpdateCheck } from './AppUpdateModal';
import { useAuth } from '../context/AuthContext';
import { useStoreSettings } from '../context/StoreSettingsContext';
import api from '../lib/axios';

interface Notification {
    id: string;
    title: string;
    message: string;
    time: string;
}

const QUICK_ROUTES = [
    { path: '/dashboard', label: 'Dashboard Overview', desc: 'Ringkasan performa & grafik' },
    { path: '/transactions', label: 'Kasir POS', desc: 'Mulai transaksi penjualan baru' },
    { path: '/transaction-history', label: 'Riwayat Transaksi', desc: 'Struk, void, dan refund' },
    { path: '/products', label: 'Daftar Produk', desc: 'Tambah & kelola katalog produk' },
    { path: '/categories', label: 'Kategori Produk', desc: 'Kelompokkan item toko' },
    { path: '/inventory', label: 'Manajemen Stok', desc: 'Stok rendah & penyesuaian opname' },
    { path: '/customers', label: 'Pelanggan & CRM', desc: 'Member & poin loyalitas' },
    { path: '/cash-management', label: 'Arus Kas Sesi', desc: 'Buka/tutup shift kasir' },
    { path: '/reports', label: 'Laporan Bisnis', desc: 'Omzet, profit, dan jam ramai' },
    { path: '/vouchers', label: 'Voucher & Promo', desc: 'Kode promo pelanggan' },
    { path: '/discounts', label: 'Aturan Diskon', desc: 'Harga grosir, paket kardus & promo' },
    { path: '/employees', label: 'Data Karyawan', desc: 'Kelola akun kasir & admin' },
    { path: '/audit-logs', label: 'Audit Logs', desc: 'Riwayat aktivitas keamanan' },
    { path: '/ai-assistant', label: 'AI Asisten & Analitik', desc: 'Tanya data toko, bundling & anomali kasir' },
    { path: '/suppliers', label: 'Supplier & PO', desc: 'Daftar agen, kulakan & HPP rata-rata' },
    { path: '/debts', label: 'Kasbon & Piutang', desc: 'Catat kasbon pelanggan, cicilan & tagih WA' },
    { path: '/expenses', label: 'Laba Rugi & Biaya', desc: 'Pengeluaran operasional (OpEx) & net profit' },
    { path: '/settings', label: 'Pengaturan Aplikasi', desc: 'Nama aplikasi, logo, QRIS, AI, Bluetooth & Bot' },
];

const PAGE_TITLES: Record<string, string> = {
    dashboard: 'Dashboard',
    transactions: 'Kasir POS',
    'transaction-history': 'Riwayat Transaksi',
    products: 'Daftar Produk',
    categories: 'Kategori Produk',
    inventory: 'Manajemen Stok',
    customers: 'Pelanggan & CRM',
    'cash-management': 'Arus Kas Sesi',
    employees: 'Data Karyawan',
    reports: 'Laporan Bisnis',
    vouchers: 'Voucher & Promo',
    'audit-logs': 'Audit Logs',
    discounts: 'Aturan Diskon',
    'ai-assistant': 'AI Asisten',
    suppliers: 'Supplier & PO',
    debts: 'Kasbon & Piutang',
    expenses: 'Laba Rugi & Biaya',
    settings: 'Pengaturan Aplikasi',
};

const Layout = () => {
    const { user, logout } = useAuth();
    const { settings } = useStoreSettings();
    const toast = useToast();
    const location = useLocation();
    const navigate = useNavigate();
    const isMobile = useMediaQuery('(max-width: 768px)');
    const isTransactionPage = location.pathname === '/transactions';

    const [isSidebarCollapsed, setIsSidebarCollapsed] = useState(isTransactionPage);
    const [showNotifications, setShowNotifications] = useState(false);
    const [showQuickJump, setShowQuickJump] = useState(false);
    const [quickQuery, setQuickQuery] = useState('');
    const [notifications, setNotifications] = useState<Notification[]>([]);
    const [hasActiveShift, setHasActiveShift] = useState<boolean>(false);
    const [isOnline, setIsOnline] = useState<boolean>(typeof navigator !== 'undefined' ? navigator.onLine : true);
    const [showMobileMenu, setShowMobileMenu] = useState<boolean>(false);

    // Auto-close mobile bottom sheet menu on route change
    useEffect(() => {
        setShowMobileMenu(false);
    }, [location.pathname]);

    // Ensure mobile menu is strictly closed when screen is resized to desktop
    useEffect(() => {
        if (!isMobile) {
            setShowMobileMenu(false);
        }
    }, [isMobile]);

    const smoothNavigate = (to: string) => {
        if (location.pathname === to) return;
        navigate(to);
    };

    // Network & POS server reachability detection
    useEffect(() => {
        let wasOffline = !navigator.onLine;

        const markOnline = () => {
            if (wasOffline) {
                wasOffline = false;
                setIsOnline(true);
                toast.success('Koneksi ke server POS pulih (Online)');
            } else {
                setIsOnline(true);
            }
        };

        const markOffline = () => {
            if (!wasOffline) {
                wasOffline = true;
                setIsOnline(false);
                toast.warning('Koneksi ke server POS terputus — periksa jaringan atau server');
            } else {
                setIsOnline(false);
            }
        };

        const checkHealth = async () => {
            if (!navigator.onLine) {
                markOffline();
                return;
            }
            try {
                await api.get('/health', { timeout: 5000 });
                markOnline();
            } catch {
                markOffline();
            }
        };

        window.addEventListener('online', checkHealth);
        window.addEventListener('offline', markOffline);
        window.addEventListener('pos:server-online', markOnline);
        window.addEventListener('pos:server-offline', markOffline);

        const healthInterval = setInterval(checkHealth, 30000);

        return () => {
            window.removeEventListener('online', checkHealth);
            window.removeEventListener('offline', markOffline);
            window.removeEventListener('pos:server-online', markOnline);
            window.removeEventListener('pos:server-offline', markOffline);
            clearInterval(healthInterval);
        };
    }, []);

    // Change Password modal state
    const [showChangePassword, setShowChangePassword] = useState(false);
    const [newPassword, setNewPassword] = useState('');
    const [confirmPassword, setConfirmPassword] = useState('');
    const [isSavingPassword, setIsSavingPassword] = useState(false);

    const canManageStoreSettings = Boolean(
        user?.role === 'OWNER' ||
        user?.role === 'ADMIN' ||
        user?.permissions?.includes('role.manage') ||
        user?.permissions?.includes('product.crud')
    );

    // Auto-collapse sidebar on POS Kasir page for maximum catalog space
    useEffect(() => {
        if (isTransactionPage) {
            setIsSidebarCollapsed(true);
        }
    }, [isTransactionPage]);

    // Keyboard shortcut Ctrl+K / Cmd+K for quick navigation
    useEffect(() => {
        const onKeyDown = (e: KeyboardEvent) => {
            if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
                e.preventDefault();
                setQuickQuery('');
                setShowQuickJump((prev) => !prev);
            }
        };
        window.addEventListener('keydown', onKeyDown);
        return () => window.removeEventListener('keydown', onKeyDown);
    }, []);

    useEffect(() => {
        const fetchAlertsAndShift = async () => {
            try {
                const [lowStockRes, shiftRes, expRes] = await Promise.allSettled([
                    api.get('/stock-movements/low-stock'),
                    api.get('/cash-sessions/active'),
                    api.get('/stock-movements/batches', { params: { days: 30 } }),
                ]);

                const combinedNotifs: Notification[] = [];

                if (expRes.status === 'fulfilled') {
                    const batches = Array.isArray(expRes.value.data?.batches) ? expRes.value.data.batches : [];
                    batches.slice(0, 8).forEach((b: any) => {
                        combinedNotifs.push({
                            id: `exp-${b.id}`,
                            title: b.daysLeft < 0 ? 'Batch Kedaluwarsa!' : 'Mendekati Kedaluwarsa',
                            message: `${b.product?.name || 'Produk'} (${b.remainingQuantity} pcs) · Exp ${b.expiryDate}`,
                            time: b.daysLeft < 0 ? `Lewat ${Math.abs(b.daysLeft)} hari` : `${b.daysLeft} hari lagi`,
                        });
                    });
                }

                if (lowStockRes.status === 'fulfilled') {
                    const lowStock = Array.isArray(lowStockRes.value.data) ? lowStockRes.value.data : [];
                    lowStock.forEach((p: any) => {
                        combinedNotifs.push({
                            id: `stock-${p.id}`,
                            title: 'Stok Rendah',
                            message: `${p.name} hanya tersisa ${p.stock} item`,
                            time: 'Baru saja',
                        });
                    });
                }

                setNotifications(combinedNotifs);

                const activeShift = shiftRes.status === 'fulfilled' ? (shiftRes.value.data?.id ? shiftRes.value.data : shiftRes.value.data?.session) : null;
                if (activeShift && activeShift.id) {
                    setHasActiveShift(true);
                } else {
                    setHasActiveShift(false);
                }
            } catch (error) {
                console.error('Error fetching header status', error);
            }
        };

        fetchAlertsAndShift();
        const interval = setInterval(fetchAlertsAndShift, 60000);
        return () => clearInterval(interval);
    }, [location.pathname]);

    const handleChangePassword = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!newPassword || newPassword.length < 6) {
            toast.warning('Password minimal 6 karakter');
            return;
        }
        if (newPassword !== confirmPassword) {
            toast.error('Konfirmasi password tidak cocok');
            return;
        }
        if (!user?.id) return;
        setIsSavingPassword(true);
        try {
            await api.post(`/users/${user.id}/reset-password`, { newPassword });
            toast.success('Password berhasil diperbarui');
            setShowChangePassword(false);
            setNewPassword('');
            setConfirmPassword('');
        } catch (err: any) {
            toast.error(err.response?.data?.message || 'Gagal mengganti password');
        } finally {
            setIsSavingPassword(false);
        }
    };

    const pathKey = location.pathname.replace('/', '');
    const pageTitle = PAGE_TITLES[pathKey] || 'Dashboard';

    useEffect(() => {
        document.title = `${pageTitle} · ${settings.appName}`;
    }, [pageTitle, settings.appName]);

    const filteredQuickRoutes = QUICK_ROUTES.filter(
        (r) =>
            r.label.toLowerCase().includes(quickQuery.toLowerCase()) ||
            r.desc.toLowerCase().includes(quickQuery.toLowerCase())
    );

    const sideNavElement = (
        <SideNav
            collapsible={{
                isCollapsed: isSidebarCollapsed,
                onCollapsedChange: setIsSidebarCollapsed,
                hasButton: false,
            }}
        >
            <NavMenuContent />
        </SideNav>
    );

    const topNavElement = (
        <TopNav
            label="Navigasi atas"
            style={{
                minHeight: isMobile ? 58 : 64,
                padding: isMobile ? '8px 12px' : '10px 24px',
                alignItems: 'center',
                boxShadow: '0 1px 3px rgba(0, 0, 0, 0.04)',
                borderBottom: '1px solid #e4e4e7',
                backgroundColor: '#ffffff',
            }}
            startContent={
                isMobile ? undefined : (
                    <IconButton
                        variant="ghost"
                        size="sm"
                        label={isSidebarCollapsed ? 'Perluas sidebar' : 'Ciutkan sidebar'}
                        tooltip={isSidebarCollapsed ? 'Perluas sidebar' : 'Ciutkan sidebar'}
                        icon={isSidebarCollapsed ? <PanelLeftOpen size={18} /> : <PanelLeftClose size={18} />}
                        onClick={() => setIsSidebarCollapsed((prev) => !prev)}
                    />
                )
            }
            heading={
                <div style={{ display: 'flex', alignItems: 'center', gap: isMobile ? 8 : 11, minWidth: 0, marginRight: isMobile ? 10 : 0 }}>
                    <div
                        style={{
                            width: isMobile ? 34 : 38,
                            height: isMobile ? 34 : 38,
                            borderRadius: isMobile ? 9 : 11,
                            background: settings.logoUrl ? '#ffffff' : 'linear-gradient(135deg, #18181b 0%, #27272a 100%)',
                            border: settings.logoUrl ? '1px solid #e4e4e7' : 'none',
                            color: '#ffffff',
                            display: 'flex',
                            alignItems: 'center',
                            justifyContent: 'center',
                            boxShadow: '0 2px 7px rgba(0, 0, 0, 0.10)',
                            overflow: 'hidden',
                            flexShrink: 0,
                        }}
                    >
                        <SafeImage
                            src={settings.logoUrl}
                            alt={settings.appName}
                            style={{ width: '100%', height: '100%', objectFit: 'contain', padding: 3 }}
                            fallback={<Store size={isMobile ? 18 : 20} />}
                        />
                    </div>
                    <div style={{ display: 'flex', flexDirection: 'column', gap: 1, minWidth: 0 }}>
                        <div style={{ display: 'flex', alignItems: 'center', gap: 5, minWidth: 0 }}>
                            <span
                                style={{
                                    fontSize: isMobile ? 14 : 16,
                                    fontWeight: 750,
                                    color: '#09090b',
                                    letterSpacing: '-0.025em',
                                    lineHeight: 1.2,
                                    whiteSpace: 'nowrap',
                                    overflow: 'hidden',
                                    textOverflow: 'ellipsis',
                                }}
                            >
                                {settings.appName}
                            </span>
                            <span
                                style={{
                                    width: 7,
                                    height: 7,
                                    borderRadius: '50%',
                                    backgroundColor: isOnline ? '#16a34a' : '#ef4444',
                                    boxShadow: isOnline ? '0 0 6px rgba(22, 163, 74, 0.7)' : 'none',
                                    display: 'inline-block',
                                    flexShrink: 0,
                                }}
                                title={isOnline ? 'Sistem Terhubung (Online)' : 'Jaringan Terputus (Offline)'}
                            />
                        </div>
                        <span
                            style={{
                                fontSize: isMobile ? 11 : 12,
                                fontWeight: 600,
                                color: '#52525b',
                                letterSpacing: '-0.01em',
                                lineHeight: 1.15,
                                whiteSpace: 'nowrap',
                                overflow: 'hidden',
                                textOverflow: 'ellipsis',
                            }}
                        >
                            {pageTitle}
                        </span>
                    </div>
                </div>
            }
            endContent={
                <div style={{ display: 'flex', alignItems: 'center', gap: isMobile ? 6 : 12, paddingRight: isMobile ? 0 : 8, flexShrink: 0 }}>
                    {/* Shift Status Header Indicator */}
                    <button
                        type="button"
                        onClick={() => smoothNavigate('/cash-management')}
                        className={`pos-shift-badge ${hasActiveShift ? 'pos-shift-badge-active' : 'pos-shift-badge-inactive'}`}
                        title={hasActiveShift ? 'Shift Kasir Aktif - Klik untuk kelola kas' : 'Shift Kasir Tutup - Klik untuk buka shift'}
                    >
                        <span className="pos-shift-dot-container">
                            {hasActiveShift ? (
                                <>
                                    <span className="pos-shift-dot-pulse" />
                                    <span className="pos-shift-dot pos-shift-dot-green" />
                                </>
                            ) : (
                                <span className="pos-shift-dot pos-shift-dot-amber" />
                            )}
                        </span>
                        <span>{hasActiveShift ? 'Shift Aktif' : 'Shift Tutup'}</span>
                    </button>

                    {/* Notification Bell Button */}
                    <div style={{ position: 'relative' }}>
                        <button
                            type="button"
                            onClick={() => setShowNotifications(true)}
                            aria-label="Lihat notifikasi"
                            style={{
                                width: isMobile ? 34 : 38,
                                height: isMobile ? 34 : 38,
                                borderRadius: isMobile ? 9 : 11,
                                border: '1px solid #e4e4e7',
                                backgroundColor: '#ffffff',
                                color: '#3f3f46',
                                display: 'flex',
                                alignItems: 'center',
                                justifyContent: 'center',
                                cursor: 'pointer',
                                transition: 'all 150ms ease',
                                boxShadow: '0 1px 3px rgba(0, 0, 0, 0.04)',
                            }}
                        >
                            <Bell size={isMobile ? 16 : 18} />
                        </button>
                        {notifications.length > 0 && (
                            <span
                                style={{
                                    position: 'absolute',
                                    top: -3,
                                    right: -3,
                                    minWidth: 16,
                                    height: 16,
                                    padding: '0 4px',
                                    borderRadius: 999,
                                    backgroundColor: '#ef4444',
                                    color: '#ffffff',
                                    fontSize: 10,
                                    fontWeight: 700,
                                    display: 'flex',
                                    alignItems: 'center',
                                    justifyContent: 'center',
                                    border: '2px solid #ffffff',
                                }}
                            >
                                {notifications.length}
                            </span>
                        )}
                    </div>

                    {!isMobile && (
                        <div style={{ width: 1, height: 22, backgroundColor: '#e4e4e7' }} />
                    )}

                    {/* Profile Dropdown (Desktop) / Quick Menu Trigger (Mobile) */}
                    {isMobile ? (
                        <button
                            type="button"
                            onClick={() => setShowMobileMenu(true)}
                            aria-label="Buka menu profil kasir"
                            style={{
                                display: 'flex',
                                alignItems: 'center',
                                background: 'transparent',
                                border: 'none',
                                padding: 0,
                                cursor: 'pointer',
                            }}
                        >
                            <div
                                style={{
                                    width: 34,
                                    height: 34,
                                    borderRadius: 9,
                                    backgroundColor: '#f4f4f5',
                                    color: '#18181b',
                                    fontWeight: 700,
                                    fontSize: 14,
                                    display: 'flex',
                                    alignItems: 'center',
                                    justifyContent: 'center',
                                    boxShadow: '0 1px 3px rgba(0, 0, 0, 0.04)',
                                    border: '1px solid #e4e4e7',
                                    transition: 'all 150ms ease',
                                }}
                            >
                                {(user?.name || 'A').charAt(0).toUpperCase()}
                            </div>
                        </button>
                    ) : (
                        <DropdownMenu
                            alignment="end"
                            menuWidth={220}
                            renderTrigger={(triggerProps) => (
                                <button
                                    {...(triggerProps as any)}
                                    type="button"
                                    style={{
                                        display: 'flex',
                                        alignItems: 'center',
                                        gap: 8,
                                        padding: '4px 10px 4px 4px',
                                        borderRadius: 999,
                                        border: '1px solid #e4e4e7',
                                        backgroundColor: '#ffffff',
                                        cursor: 'pointer',
                                    }}
                                >
                                    <Avatar name={user?.name || 'Admin'} size="sm" />
                                    <VStack align="start" gap={0}>
                                        <Text size="sm" weight="semibold">{user?.name || 'Admin'}</Text>
                                        <Text size="2xs" color="secondary">{user?.role || 'OWNER'}</Text>
                                    </VStack>
                                    <ChevronDown size={14} color="#71717a" />
                                </button>
                            )}
                        >
                            {canManageStoreSettings && (
                                <DropdownMenuItem
                                    label="Pengaturan Aplikasi"
                                    description="Nama aplikasi, logo, QRIS, rekening & struk"
                                    icon={<Settings size={15} />}
                                    onClick={() => smoothNavigate('/settings')}
                                />
                            )}
                            <DropdownMenuItem
                                label="Pembaruan & Info Versi"
                                description="Cek rilis & fitur terbaru"
                                icon={<Sparkles size={15} color="#059669" />}
                                onClick={() => triggerAppUpdateCheck()}
                            />
                            <DropdownMenuItem
                                label="Ganti Password"
                                description="Ubah kata sandi akun Anda"
                                icon={<KeyRound size={15} />}
                                onClick={() => {
                                    setNewPassword('');
                                    setConfirmPassword('');
                                    setShowChangePassword(true);
                                }}
                            />
                            <DropdownMenuDivider />
                            <DropdownMenuItem
                                label="Keluar"
                                description="Akhiri sesi login"
                                icon={<LogOut size={15} />}
                                variant="destructive"
                                onClick={logout}
                            />
                        </DropdownMenu>
                    )}
                </div>
            }
        />
    );

    return (
        <>
            <AppShell
                height="fill"
                variant="wash"
                contentPadding={0}
                topNav={topNavElement}
                sideNav={isMobile ? undefined : sideNavElement}
            >
                {!isOnline && (
                    <div
                        role="alert"
                        style={{
                            width: '100%',
                            backgroundColor: '#fef2f2',
                            borderBottom: '1px solid #fecaca',
                            color: '#b91c1c',
                            padding: isMobile ? '8px 14px' : '8px 24px',
                            fontSize: 12.5,
                            fontWeight: 600,
                            display: 'flex',
                            alignItems: 'center',
                            justifyContent: 'center',
                            gap: 8,
                            flexShrink: 0,
                        }}
                    >
                        <AlertTriangle size={15} />
                        <span>
                            Koneksi ke server POS terputus. Pastikan server toko menyala dan WiFi/LAN terhubung.
                        </span>
                    </div>
                )}
                <div
                    key={location.pathname}
                    className="pos-page-enter"
                    style={{
                        width: '100%',
                        maxWidth: isTransactionPage ? '100%' : 1400,
                        height: isTransactionPage ? '100%' : undefined,
                        display: isTransactionPage ? 'flex' : 'block',
                        flexDirection: isTransactionPage ? 'column' : undefined,
                        flex: isTransactionPage ? '1 1 auto' : undefined,
                        minHeight: 0,
                        margin: '0 auto',
                        padding: isTransactionPage ? 0 : isMobile ? '12px 14px' : '24px 32px',
                        paddingBottom: isTransactionPage
                            ? (isMobile ? 'calc(80px + env(safe-area-inset-bottom, 12px))' : 0)
                            : (isMobile ? 'calc(80px + env(safe-area-inset-bottom, 12px))' : '36px'),
                        boxSizing: 'border-box',
                    }}
                >
                    <Outlet />
                </div>
            </AppShell>

            {/* Mobile Bottom Navigation Bar */}
            {isMobile && (
                <BottomNavBar
                    isMenuOpen={showMobileMenu}
                    onToggleMenu={() => setShowMobileMenu((prev) => !prev)}
                />
            )}

            {/* Native Mobile Menu & Operations BottomSheet - Mobile Only */}
            {isMobile && (
                <BottomSheet
                    isOpen={showMobileMenu}
                    onOpenChange={setShowMobileMenu}
                    label="Menu & Fitur Lengkap"
                    height="tall"
                    padding={4}
                >
                    <VStack gap={4} paddingBlockEnd={6}>
                        {/* User Profile Card */}
                    <Card padding={3} variant="muted" elevation="none">
                        <HStack justify="between" align="center">
                            <HStack gap={3} align="center">
                                <Avatar name={user?.name || 'Admin'} size="md" />
                                <VStack gap={0.5}>
                                    <Text size="sm" weight="bold">{user?.name || 'Administrator'}</Text>
                                    <HStack gap={1.5} align="center">
                                        <Badge variant="neutral" label={user?.role || 'OWNER'} />
                                        <Text size="xsm" color="secondary">@{user?.username || 'admin'}</Text>
                                    </HStack>
                                </VStack>
                            </HStack>
                        </HStack>
                    </Card>

                    {/* Shift Status Quick Action */}
                    <div
                        onClick={() => {
                            setShowMobileMenu(false);
                            smoothNavigate('/cash-management');
                        }}
                        style={{
                            display: 'flex',
                            alignItems: 'center',
                            justifyContent: 'space-between',
                            padding: '10px 14px',
                            borderRadius: 10,
                            backgroundColor: hasActiveShift ? '#ecfdf5' : '#fffbeb',
                            border: hasActiveShift ? '1px solid #a7f3d0' : '1px solid #fde68a',
                            cursor: 'pointer',
                        }}
                    >
                        <HStack gap={2} align="center">
                            <span className="pos-shift-dot-container">
                                {hasActiveShift ? (
                                    <>
                                        <span className="pos-shift-dot-pulse" />
                                        <span className="pos-shift-dot pos-shift-dot-green" />
                                    </>
                                ) : (
                                    <span className="pos-shift-dot pos-shift-dot-amber" />
                                )}
                            </span>
                            <VStack gap={0}>
                                <Text size="sm" weight="semibold">Status Kasir</Text>
                                <Text size="xsm" color="secondary">
                                    {hasActiveShift ? 'Sesi kasir aktif' : 'Belum ada sesi shift'}
                                </Text>
                            </VStack>
                        </HStack>
                        <Badge
                            variant={hasActiveShift ? 'success' : 'warning'}
                            label={hasActiveShift ? 'Shift Aktif' : 'Shift Tutup'}
                        />
                    </div>

                    <Divider />

                    {/* Katalog & Produk */}
                    <VStack gap={2}>
                        <Text size="xsm" weight="bold" color="secondary" style={{ textTransform: 'uppercase', letterSpacing: 0.6 }}>
                            Katalog & Produk
                        </Text>
                        <div style={{ display: 'grid', gridTemplateColumns: 'repeat(2, 1fr)', gap: 8 }}>
                            {[
                                { path: '/products', label: 'Daftar Produk', sub: 'Katalog & SKU', icon: Package, bg: '#f5f3ff', color: '#7c3aed' },
                                { path: '/categories', label: 'Kategori', sub: 'Grup Menu', icon: Tags, bg: '#ecfeff', color: '#0891b2' },
                                { path: '/inventory', label: 'Manajemen Stok', sub: 'Stok & Expired', icon: Warehouse, bg: '#fffbeb', color: '#d97706' },
                                { path: '/suppliers', label: 'Supplier & PO', sub: 'Kulakan & HPP', icon: Truck, bg: '#f0f9ff', color: '#0284c7' },
                                { path: '/discounts', label: 'Aturan Diskon', sub: 'Grosir & Promo', icon: Percent, bg: '#fff7ed', color: '#ea580c' },
                                { path: '/vouchers', label: 'Voucher Belanja', sub: 'Kupon Kasir', icon: Ticket, bg: '#f0fdfa', color: '#0d9488' },
                            ].map((m) => {
                                const Icon = m.icon;
                                const isSel = location.pathname === m.path;
                                return (
                                    <div
                                        key={m.path}
                                        onClick={() => {
                                            setShowMobileMenu(false);
                                            smoothNavigate(m.path);
                                        }}
                                        className="pos-menu-tile"
                                        style={{
                                            borderColor: isSel ? '#18181b' : '#e4e4e7',
                                            backgroundColor: isSel ? '#fafafa' : '#ffffff',
                                        }}
                                    >
                                        <div
                                            style={{
                                                width: 32,
                                                height: 32,
                                                borderRadius: 8,
                                                backgroundColor: m.bg,
                                                color: m.color,
                                                display: 'flex',
                                                alignItems: 'center',
                                                justifyContent: 'center',
                                                flexShrink: 0,
                                            }}
                                        >
                                            <Icon size={16} />
                                        </div>
                                        <div style={{ display: 'flex', flexDirection: 'column', minWidth: 0, overflow: 'hidden' }}>
                                            <span style={{ fontSize: 13, fontWeight: isSel ? 700 : 600, color: '#18181b', whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>
                                                {m.label}
                                            </span>
                                            <span style={{ fontSize: 10, color: '#71717a', whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>
                                                {m.sub}
                                            </span>
                                        </div>
                                    </div>
                                );
                            })}
                        </div>
                    </VStack>

                    {/* Operasional & Tim */}
                    <VStack gap={2}>
                        <Text size="xsm" weight="bold" color="secondary" style={{ textTransform: 'uppercase', letterSpacing: 0.6 }}>
                            Operasional & Tim
                        </Text>
                        <div style={{ display: 'grid', gridTemplateColumns: 'repeat(2, 1fr)', gap: 8 }}>
                            {[
                                { path: '/ai-assistant', label: 'AI Asisten', sub: 'Tanya Data & Bundling', icon: Sparkles, bg: '#f5f3ff', color: '#7c3aed' },
                                { path: '/debts', label: 'Kasbon', sub: 'Piutang & Cicilan', icon: HandCoins, bg: '#fffbeb', color: '#d97706' },
                                { path: '/expenses', label: 'Laba Rugi', sub: 'OpEx & Net Profit', icon: Receipt, bg: '#fef2f2', color: '#dc2626' },
                                { path: '/customers', label: 'Pelanggan CRM', sub: 'Poin & Member', icon: Users, bg: '#eff6ff', color: '#2563eb' },
                                { path: '/cash-management', label: 'Arus Kas', sub: 'Shift & Laci', icon: Wallet, bg: '#ecfdf5', color: '#059669' },
                                { path: '/employees', label: 'Karyawan', sub: 'Staff & Kasir', icon: UserCog, bg: '#eef2ff', color: '#4f46e5' },
                                { path: '/reports', label: 'Laporan Bisnis', sub: 'Omzet & Margin', icon: BarChart3, bg: '#fdf2f8', color: '#db2777' },
                                { path: '/audit-logs', label: 'Audit Log', sub: 'Jejak Aktivitas', icon: ShieldCheck, bg: '#f8fafc', color: '#475569' },
                            ].map((m) => {
                                const Icon = m.icon;
                                const isSel = location.pathname === m.path;
                                return (
                                    <div
                                        key={m.path}
                                        onClick={() => {
                                            setShowMobileMenu(false);
                                            smoothNavigate(m.path);
                                        }}
                                        className="pos-menu-tile"
                                        style={{
                                            borderColor: isSel ? '#18181b' : '#e4e4e7',
                                            backgroundColor: isSel ? '#fafafa' : '#ffffff',
                                        }}
                                    >
                                        <div
                                            style={{
                                                width: 32,
                                                height: 32,
                                                borderRadius: 8,
                                                backgroundColor: m.bg,
                                                color: m.color,
                                                display: 'flex',
                                                alignItems: 'center',
                                                justifyContent: 'center',
                                                flexShrink: 0,
                                            }}
                                        >
                                            <Icon size={16} />
                                        </div>
                                        <div style={{ display: 'flex', flexDirection: 'column', minWidth: 0, overflow: 'hidden' }}>
                                            <span style={{ fontSize: 13, fontWeight: isSel ? 700 : 600, color: '#18181b', whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>
                                                {m.label}
                                            </span>
                                            <span style={{ fontSize: 10, color: '#71717a', whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>
                                                {m.sub}
                                            </span>
                                        </div>
                                    </div>
                                );
                            })}
                        </div>
                    </VStack>

                    <Divider />

                    {/* Account Settings Actions */}
                    <VStack gap={2}>
                        {canManageStoreSettings && (
                            <Button
                                variant="secondary"
                                label="Pengaturan Aplikasi"
                                icon={<Settings size={16} />}
                                width="100%"
                                onClick={() => {
                                    setShowMobileMenu(false);
                                    smoothNavigate('/settings');
                                }}
                            />
                        )}
                        <Button
                            variant="secondary"
                            label="Pembaruan & Info Versi"
                            icon={<Sparkles size={16} color="#059669" />}
                            width="100%"
                            onClick={() => {
                                setShowMobileMenu(false);
                                triggerAppUpdateCheck();
                            }}
                        />
                        <Button
                            variant="secondary"
                            label="Ganti Password"
                            icon={<KeyRound size={16} />}
                            width="100%"
                            onClick={() => {
                                setShowMobileMenu(false);
                                setShowChangePassword(true);
                            }}
                        />
                        <Button
                            variant="destructive"
                            label="Keluar dari Akun"
                            icon={<LogOut size={16} />}
                            width="100%"
                            onClick={logout}
                        />
                    </VStack>
                </VStack>
            </BottomSheet>
            )}

            {/* Change Password Modal */}
            <Modal
                isOpen={showChangePassword}
                onClose={() => setShowChangePassword(false)}
                title="Ganti Password"
                subtitle={`Akun: ${user?.name || 'Admin'} (${user?.role || 'OWNER'})`}
                width={420}
            >
                <form onSubmit={handleChangePassword}>
                    <VStack gap={4}>
                        <TextInput
                            type="password"
                            label="Password Baru"
                            placeholder="Minimal 6 karakter"
                            value={newPassword}
                            onChange={(v) => setNewPassword(v)}
                            isRequired
                            hasAutoFocus
                        />
                        <TextInput
                            type="password"
                            label="Konfirmasi Password Baru"
                            placeholder="Ulangi password baru"
                            value={confirmPassword}
                            onChange={(v) => setConfirmPassword(v)}
                            isRequired
                        />
                        <HStack justify="end" gap={2}>
                            <Button
                                variant="secondary"
                                label="Batal"
                                onClick={() => setShowChangePassword(false)}
                            />
                            <Button
                                type="submit"
                                variant="primary"
                                label="Simpan Password"
                                isLoading={isSavingPassword}
                            />
                        </HStack>
                    </VStack>
                </form>
            </Modal>

            {/* Quick Navigation Command Modal (Ctrl+K) */}
            <Modal
                isOpen={showQuickJump}
                onClose={() => setShowQuickJump(false)}
                title="Navigasi Cepat"
                subtitle="Pindah halaman instan dengan keyboard atau klik"
                width={480}
            >
                <VStack gap={3}>
                    <TextInput
                        label="Cari halaman"
                        isLabelHidden
                        type="search"
                        placeholder="Ketik nama menu (mis. Kasir, Produk, Laporan)..."
                        value={quickQuery}
                        onChange={(v) => setQuickQuery(v)}
                        startIcon={<Search size={16} />}
                        hasAutoFocus
                        onEnter={() => {
                            if (filteredQuickRoutes.length > 0) {
                                smoothNavigate(filteredQuickRoutes[0].path);
                                setShowQuickJump(false);
                            }
                        }}
                    />
                    <VStack gap={1} style={{ maxHeight: 320, overflowY: 'auto' }}>
                        {filteredQuickRoutes.map((item) => (
                            <div
                                key={item.path}
                                className="pos-row-hover"
                                onClick={() => {
                                    smoothNavigate(item.path);
                                    setShowQuickJump(false);
                                }}
                                style={{
                                    cursor: 'pointer',
                                    padding: '10px 12px',
                                    marginInline: 0,
                                    display: 'flex',
                                    justifyContent: 'space-between',
                                    alignItems: 'center',
                                }}
                            >
                                <VStack gap={0}>
                                    <Text size="sm" weight="semibold">{item.label}</Text>
                                    <Text size="xsm" color="secondary">{item.desc}</Text>
                                </VStack>
                                <ArrowRight size={15} color="#71717a" />
                            </div>
                        ))}
                        {filteredQuickRoutes.length === 0 && (
                            <EmptyState title="Menu tidak ditemukan" isCompact />
                        )}
                    </VStack>
                </VStack>
            </Modal>

            {/* Notifications Drawer */}
            <Drawer
                isOpen={showNotifications}
                onOpenChange={setShowNotifications}
                label="Notifikasi Stok"
                side="end"
                width={360}
                padding={4}
            >
                <VStack gap={4} height="100%">
                    <HStack justify="between" align="center" gap={2}>
                        <HStack gap={2} align="center">
                            <Heading level={4} weight="semibold">Notifikasi</Heading>
                            <Badge
                                variant={notifications.length > 0 ? 'warning' : 'neutral'}
                                label={`${notifications.length} Baru`}
                            />
                        </HStack>
                        <IconButton
                            variant="ghost"
                            size="sm"
                            label="Tutup notifikasi"
                            icon={<X size={18} />}
                            onClick={() => setShowNotifications(false)}
                        />
                    </HStack>
                    <Divider />
                    <VStack gap={2} style={{ flex: 1, overflowY: 'auto' }}>
                        {notifications.length > 0 ? (
                            notifications.map((n) => (
                                <Card key={n.id} padding={3} variant="muted" elevation="none">
                                    <HStack gap={3} align="start">
                                        <AlertTriangle size={18} color="#d97706" style={{ flexShrink: 0, marginTop: 2 }} />
                                        <VStack gap={0.5}>
                                            <Text size="sm" weight="semibold">{n.title}</Text>
                                            <Text size="sm" color="secondary">{n.message}</Text>
                                            <Text size="2xs" color="secondary">{n.time}</Text>
                                        </VStack>
                                    </HStack>
                                </Card>
                            ))
                        ) : (
                            <EmptyState
                                title="Tidak ada notifikasi"
                                description="Semua stok produk dalam kondisi aman."
                                isCompact
                            />
                        )}
                    </VStack>
                    {notifications.length > 0 && (
                        <>
                            <Divider />
                            <Button
                                variant="secondary"
                                label="Cek Inventaris"
                                icon={<ArrowRight size={16} />}
                                width="100%"
                                onClick={() => {
                                    setShowNotifications(false);
                                    smoothNavigate('/inventory');
                                }}
                            />
                        </>
                    )}
                </VStack>
            </Drawer>
            <AppUpdateModal />
        </>
    );
};

export default Layout;
