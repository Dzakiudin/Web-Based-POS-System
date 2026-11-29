import { useEffect, useState } from 'react';
import {
    Wallet,
    Plus,
    MessageCircle,
    CheckCircle2,
    AlertTriangle,
    Clock,
    CreditCard,
} from 'lucide-react';
import { Card } from '@astryxdesign/core/Card';
import { Button } from '@astryxdesign/core/Button';
import { Badge } from '@astryxdesign/core/Badge';
import { VStack } from '@astryxdesign/core/VStack';
import { HStack } from '@astryxdesign/core/HStack';
import { Grid } from '@astryxdesign/core/Grid';
import { Text } from '@astryxdesign/core/Text';
import { TextInput } from '@astryxdesign/core/TextInput';
import { Selector } from '@astryxdesign/core/Selector';
import { SegmentedControl, SegmentedControlItem } from '@astryxdesign/core/SegmentedControl';
import { EmptyState } from '@astryxdesign/core/EmptyState';
import { useMediaQuery } from '@astryxdesign/core/hooks';
import PageHeader from '../components/PageHeader';
import StatCard from '../components/StatCard';
import Modal from '../components/Modal';
import { useToast } from '../components/Toast';
import { useStoreSettings } from '../context/StoreSettingsContext';
import api from '../lib/axios';

const Debts = () => {
    const isMobile = useMediaQuery('(max-width: 768px)');
    const toast = useToast();
    const { settings } = useStoreSettings();

    const [statusFilter, setStatusFilter] = useState('');
    const [summary, setSummary] = useState({ totalOutstanding: 0, overdueCount: 0, activeCount: 0 });
    const [debts, setDebts] = useState<any[]>([]);
    const [customers, setCustomers] = useState<any[]>([]);
    const [loading, setLoading] = useState(true);

    // Create manual kasbon modal
    const [showCreate, setShowCreate] = useState(false);
    const [createForm, setCreateForm] = useState({
        customerId: '',
        totalAmount: '',
        dueDate: '',
        notes: '',
    });

    // Pay installment modal
    const [payingDebt, setPayingDebt] = useState<any>(null);
    const [payForm, setPayForm] = useState({ amount: '', method: 'CASH', notes: '' });

    const fetchData = async () => {
        setLoading(true);
        try {
            const [dRes, cRes] = await Promise.all([
                api.get('/debts', { params: statusFilter ? { status: statusFilter } : {} }),
                api.get('/customers'),
            ]);
            setSummary(dRes.data?.summary || { totalOutstanding: 0, overdueCount: 0, activeCount: 0 });
            setDebts(Array.isArray(dRes.data?.debts) ? dRes.data.debts : []);
            setCustomers(Array.isArray(cRes.data) ? cRes.data : []);
        } catch (err) {
            console.error(err);
        } finally {
            setLoading(false);
        }
    };

    useEffect(() => {
        fetchData();
    }, [statusFilter]);

    const handleCreateDebt = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!createForm.customerId) return toast.error('Pilih pelanggan terlebih dahulu');
        const amt = Number(createForm.totalAmount);
        if (!amt || amt <= 0) return toast.error('Nominal kasbon harus > Rp 0');
        try {
            await api.post('/debts', {
                customerId: Number(createForm.customerId),
                totalAmount: amt,
                dueDate: createForm.dueDate || undefined,
                notes: createForm.notes || undefined,
            });
            toast.success('Catatan kasbon berhasil dibuat');
            setShowCreate(false);
            setCreateForm({ customerId: '', totalAmount: '', dueDate: '', notes: '' });
            fetchData();
        } catch (e: any) {
            toast.error(e.response?.data?.message || 'Gagal mencatat kasbon');
        }
    };

    const handlePayDebt = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!payingDebt) return;
        const amt = Number(payForm.amount);
        if (!amt || amt <= 0) return toast.error('Masukkan nominal pembayaran');
        try {
            const res = await api.post(`/debts/${payingDebt.id}/pay`, {
                amount: amt,
                method: payForm.method,
                notes: payForm.notes || undefined,
            });
            toast.success(res.data?.message || 'Pembayaran dicatat');
            setPayingDebt(null);
            setPayForm({ amount: '', method: 'CASH', notes: '' });
            fetchData();
        } catch (e: any) {
            toast.error(e.response?.data?.message || 'Gagal memproses pembayaran');
        }
    };

    const sendWhatsappReminder = (d: any) => {
        const raw = String(d.customer?.phone || '').replace(/[^0-9]/g, '');
        const wa = raw.startsWith('0') ? `62${raw.slice(1)}` : raw;
        const msg = `Halo Kak ${d.customer?.name},\nPengingat ramah dari *${settings.storeName}* mengenai tagihan kasbon${d.receiptNumber ? ` (${d.receiptNumber})` : ''}:\n\nSisa tagihan: *Rp ${Number(d.remainingAmount).toLocaleString('id-ID')}*${d.dueDate ? `\nJatuh tempo: ${d.dueDate}` : ''}\n\nTerima kasih banyak atas kerja samanya!`;
        window.open(`https://wa.me/${wa}?text=${encodeURIComponent(msg)}`, '_blank', 'noopener,noreferrer');
    };

    const customerOptions = [
        { value: '', label: 'Pilih Pelanggan...' },
        ...customers.map((c) => ({ value: String(c.id), label: `${c.name}${c.phone ? ` (${c.phone})` : ''}` })),
    ];

    return (
        <VStack gap={4} width="100%">
            <PageHeader
                title="Kasbon & Piutang Pelanggan"
                subtitle="Catat transaksi tempo/kasbon, pantau jatuh tempo, terima cicilan, dan kirim pengingat WhatsApp"
                badge={<Badge variant={summary.overdueCount > 0 ? 'error' : 'neutral'} label={`${summary.activeCount} Aktif`} />}
                actions={
                    <Button
                        variant="primary"
                        label="Catat Kasbon"
                        icon={<Plus size={16} />}
                        width={isMobile ? '100%' : undefined}
                        onClick={() => setShowCreate(true)}
                    />
                }
            />

            {isMobile ? (
                <div style={{ display: 'grid', gridTemplateColumns: 'repeat(2, minmax(0, 1fr))', gap: 10, width: '100%' }}>
                    <div style={{ gridColumn: '1 / -1' }}>
                        <StatCard
                            title="Total Piutang Aktif"
                            value={`Rp ${Number(summary.totalOutstanding || 0).toLocaleString('id-ID')}`}
                            icon={<Wallet size={18} />}
                        />
                    </div>
                    <StatCard
                        title="Belum Lunas"
                        value={String(summary.activeCount || 0)}
                        icon={<Clock size={18} />}
                    />
                    <StatCard
                        title="Jatuh Tempo"
                        value={String(summary.overdueCount || 0)}
                        icon={<AlertTriangle size={18} />}
                        badgeLabel={summary.overdueCount > 0 ? 'Tagih' : 'Aman'}
                        badgeVariant={summary.overdueCount > 0 ? 'error' : 'success'}
                    />
                </div>
            ) : (
                <Grid columns={{ minWidth: 160, max: 3 }} gap={3}>
                    <StatCard
                        title="Total Piutang Aktif"
                        value={`Rp ${Number(summary.totalOutstanding || 0).toLocaleString('id-ID')}`}
                        icon={<Wallet size={18} />}
                    />
                    <StatCard
                        title="Kasbon Belum Lunas"
                        value={String(summary.activeCount || 0)}
                        icon={<Clock size={18} />}
                    />
                    <StatCard
                        title="Lewat Jatuh Tempo"
                        value={String(summary.overdueCount || 0)}
                        icon={<AlertTriangle size={18} />}
                        badgeLabel={summary.overdueCount > 0 ? 'Perlu Ditagih' : 'Aman'}
                        badgeVariant={summary.overdueCount > 0 ? 'error' : 'success'}
                    />
                </Grid>
            )}

            <div style={{ width: isMobile ? '100%' : 420 }}>
                <SegmentedControl
                    label="Filter status kasbon"
                    value={statusFilter}
                    onChange={setStatusFilter}
                    size="sm"
                    layout="fill"
                    style={{ width: '100%' }}
                >
                    <SegmentedControlItem value="" label="Semua" />
                    <SegmentedControlItem value="UNPAID" label={isMobile ? 'Belum' : 'Belum Bayar'} />
                    <SegmentedControlItem value="PARTIAL" label="Cicilan" />
                    <SegmentedControlItem value="PAID" label="Lunas" />
                </SegmentedControl>
            </div>

            {debts.length > 0 ? (
                <VStack gap={3} width="100%">
                    {debts.map((d) => (
                        <Card key={d.id} padding={3} elevation="none" style={{ width: '100%' }}>
                            <VStack gap={2}>
                                <HStack justify="between" align="start" gap={2} wrap="wrap">
                                    <VStack gap={0.5}>
                                        <HStack gap={2} align="center" wrap="wrap">
                                            <Text size="sm" weight="bold">{d.customer?.name}</Text>
                                            <Badge
                                                variant={
                                                    d.status === 'PAID'
                                                        ? 'success'
                                                        : d.isOverdue
                                                        ? 'error'
                                                        : d.status === 'PARTIAL'
                                                        ? 'warning'
                                                        : 'neutral'
                                                }
                                                label={
                                                    d.status === 'PAID'
                                                        ? 'Lunas'
                                                        : d.isOverdue
                                                        ? 'Jatuh Tempo'
                                                        : d.status === 'PARTIAL'
                                                        ? 'Cicilan'
                                                        : 'Belum Bayar'
                                                }
                                            />
                                        </HStack>
                                        <Text size="xsm" color="secondary">
                                            {d.receiptNumber ? `${d.receiptNumber} · ` : ''}
                                            {d.dueDate ? `Jatuh tempo: ${d.dueDate}` : 'Tanpa jatuh tempo'}
                                            {d.notes ? ` · ${d.notes}` : ''}
                                        </Text>
                                    </VStack>

                                    <VStack align="end" gap={0}>
                                        <Text size="xsm" color="secondary">Sisa Tagihan</Text>
                                        <Text size="lg" weight="bold" hasTabularNumbers>
                                            Rp {Number(d.remainingAmount).toLocaleString('id-ID')}
                                        </Text>
                                        <Text size="2xs" color="secondary">
                                            Terbayar Rp {Number(d.paidAmount).toLocaleString('id-ID')} / Rp {Number(d.totalAmount).toLocaleString('id-ID')}
                                        </Text>
                                    </VStack>
                                </HStack>

                                {d.status !== 'PAID' && (
                                    <HStack gap={2} justify="end" wrap="wrap">
                                        <Button
                                            variant="ghost"
                                            size="sm"
                                            label="Tagih via WA"
                                            icon={<MessageCircle size={14} />}
                                            onClick={() => sendWhatsappReminder(d)}
                                        />
                                        <Button
                                            variant="primary"
                                            size="sm"
                                            label="Bayar / Cicil"
                                            icon={<CreditCard size={14} />}
                                            onClick={() => {
                                                setPayingDebt(d);
                                                setPayForm({
                                                    amount: String(Number(d.remainingAmount)),
                                                    method: 'CASH',
                                                    notes: '',
                                                });
                                            }}
                                        />
                                    </HStack>
                                )}

                                {d.status === 'PAID' && (
                                    <HStack gap={1} align="center">
                                        <CheckCircle2 size={14} color="#059669" />
                                        <Text size="xsm" color="secondary">Lunas ({(d.payments || []).length}x pembayaran)</Text>
                                    </HStack>
                                )}
                            </VStack>
                        </Card>
                    ))}
                </VStack>
            ) : (
                <Card padding={4} elevation="none">
                    <EmptyState
                        title={loading ? 'Memuat...' : 'Belum ada data kasbon'}
                        description="Transaksi kasir dengan metode Kasbon atau catatan piutang manual akan otomatis muncul di sini."
                    />
                </Card>
            )}

            {/* Create Kasbon Modal */}
            <Modal isOpen={showCreate} onClose={() => setShowCreate(false)} title="Catat Kasbon Baru" width={460}>
                <form onSubmit={handleCreateDebt}>
                    <VStack gap={3}>
                        <Selector
                            label="Pelanggan"
                            value={createForm.customerId}
                            onChange={(v) => setCreateForm({ ...createForm, customerId: String(v) })}
                            options={customerOptions}
                            width="100%"
                        />
                        <TextInput
                            label="Nominal Kasbon (Rp)"
                            value={createForm.totalAmount}
                            onChange={(v) => setCreateForm({ ...createForm, totalAmount: v.replace(/[^0-9]/g, '') })}
                            placeholder="50000"
                            isRequired
                            width="100%"
                        />
                        <div style={{ display: 'flex', flexDirection: 'column', gap: 4, width: '100%' }}>
                            <label style={{ fontSize: 13, fontWeight: 500, color: '#18181b' }}>Tanggal Jatuh Tempo</label>
                            <input
                                type="date"
                                value={createForm.dueDate}
                                onChange={(e) => setCreateForm({ ...createForm, dueDate: e.target.value })}
                                style={{ height: 38, padding: '0 12px', borderRadius: 8, border: '1px solid #d4d4d8', fontSize: 13.5, width: '100%', boxSizing: 'border-box' }}
                            />
                        </div>
                        <TextInput
                            label="Catatan"
                            value={createForm.notes}
                            onChange={(v) => setCreateForm({ ...createForm, notes: v })}
                            placeholder="Keterangan belanja / janji bayar"
                            width="100%"
                        />
                        <HStack gap={2} justify="end" width="100%">
                            <Button type="button" variant="secondary" label="Batal" onClick={() => setShowCreate(false)} width={isMobile ? '100%' : undefined} />
                            <Button type="submit" variant="primary" label="Simpan Kasbon" width={isMobile ? '100%' : undefined} />
                        </HStack>
                    </VStack>
                </form>
            </Modal>

            {/* Pay Debt Modal */}
            <Modal
                isOpen={Boolean(payingDebt)}
                onClose={() => setPayingDebt(null)}
                title={`Bayar Kasbon — ${payingDebt?.customer?.name || ''}`}
                width={460}
            >
                <form onSubmit={handlePayDebt}>
                    <VStack gap={3}>
                        <div style={{ padding: 12, borderRadius: 10, background: '#f4f4f5', fontSize: 13 }}>
                            Sisa tagihan saat ini:{' '}
                            <strong>Rp {Number(payingDebt?.remainingAmount || 0).toLocaleString('id-ID')}</strong>
                        </div>
                        <TextInput
                            label="Nominal Dibayar (Rp)"
                            value={payForm.amount}
                            onChange={(v) => setPayForm({ ...payForm, amount: v.replace(/[^0-9]/g, '') })}
                            isRequired
                            width="100%"
                        />
                        <Selector
                            label="Metode Pembayaran"
                            value={payForm.method}
                            onChange={(v) => setPayForm({ ...payForm, method: String(v) })}
                            options={[
                                { value: 'CASH', label: 'Tunai (Otomatis masuk kas shift)' },
                                { value: 'QRIS', label: 'QRIS' },
                                { value: 'EWALLET', label: 'Transfer / E-Wallet' },
                            ]}
                            width="100%"
                        />
                        <TextInput
                            label="Catatan Pembayaran"
                            value={payForm.notes}
                            onChange={(v) => setPayForm({ ...payForm, notes: v })}
                            placeholder="Cicilan ke-1 / Pelunasan"
                            width="100%"
                        />
                        <HStack gap={2} justify="end" width="100%">
                            <Button type="button" variant="secondary" label="Batal" onClick={() => setPayingDebt(null)} width={isMobile ? '100%' : undefined} />
                            <Button type="submit" variant="primary" label="Konfirmasi Pembayaran" width={isMobile ? '100%' : undefined} />
                        </HStack>
                    </VStack>
                </form>
            </Modal>
        </VStack>
    );
};

export default Debts;
