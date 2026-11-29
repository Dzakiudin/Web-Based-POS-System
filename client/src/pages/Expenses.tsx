import { useEffect, useState } from 'react';
import {
    Receipt,
    Plus,
    Trash2,
    TrendingUp,
    TrendingDown,
    Wallet,
    Percent,
} from 'lucide-react';
import { Card } from '@astryxdesign/core/Card';
import { Button } from '@astryxdesign/core/Button';
import { IconButton } from '@astryxdesign/core/IconButton';
import { Badge } from '@astryxdesign/core/Badge';
import { VStack } from '@astryxdesign/core/VStack';
import { HStack } from '@astryxdesign/core/HStack';
import { Grid } from '@astryxdesign/core/Grid';
import { Text } from '@astryxdesign/core/Text';
import { Heading } from '@astryxdesign/core/Heading';
import { TextInput } from '@astryxdesign/core/TextInput';
import { Selector } from '@astryxdesign/core/Selector';
import { EmptyState } from '@astryxdesign/core/EmptyState';
import { useMediaQuery } from '@astryxdesign/core/hooks';
import PageHeader from '../components/PageHeader';
import StatCard from '../components/StatCard';
import Modal from '../components/Modal';
import { useToast } from '../components/Toast';
import api from '../lib/axios';

const CATEGORY_LABELS: Record<string, string> = {
    LISTRIK_AIR: 'Listrik, Air & Internet',
    GAJI: 'Gaji & Bonus Karyawan',
    SEWA: 'Sewa Toko / Tempat',
    PERLENGKAPAN: 'Plastik, Kertas Struk & Kemasan',
    TRANSPORT: 'Transport & Ongkir Kulakan',
    MARKETING: 'Promosi & Iklan',
    PERAWATAN: 'Perawatan & Perbaikan',
    LAINNYA: 'Operasional Lainnya',
};

const getDefaultRange = () => {
    const now = new Date();
    const first = new Date(now.getFullYear(), now.getMonth(), 1);
    const fmt = (d: Date) =>
        `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
    return { start: fmt(first), end: fmt(now) };
};

const Expenses = () => {
    const isMobile = useMediaQuery('(max-width: 768px)');
    const toast = useToast();
    const defRange = getDefaultRange();

    const [startDate, setStartDate] = useState(defRange.start);
    const [endDate, setEndDate] = useState(defRange.end);
    const [pnl, setPnl] = useState<any>(null);
    const [expenses, setExpenses] = useState<any[]>([]);
    const [loading, setLoading] = useState(true);

    const [showModal, setShowModal] = useState(false);
    const [form, setForm] = useState({
        category: 'PERLENGKAPAN',
        description: '',
        amount: '',
        expenseDate: defRange.end,
        paymentMethod: 'CASH',
        notes: '',
    });

    const fetchData = async () => {
        setLoading(true);
        try {
            const [pnlRes, expRes] = await Promise.all([
                api.get('/reports/pnl', { params: { startDate, endDate } }),
                api.get('/expenses', { params: { startDate, endDate } }),
            ]);
            setPnl(pnlRes.data);
            setExpenses(Array.isArray(expRes.data?.expenses) ? expRes.data.expenses : []);
        } catch (err) {
            console.error(err);
        } finally {
            setLoading(false);
        }
    };

    useEffect(() => {
        fetchData();
    }, [startDate, endDate]);

    const handleCreate = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!form.description.trim()) return toast.error('Deskripsi pengeluaran wajib diisi');
        const amt = Number(form.amount);
        if (!amt || amt <= 0) return toast.error('Nominal harus > Rp 0');
        try {
            await api.post('/expenses', {
                ...form,
                amount: amt,
            });
            toast.success('Pengeluaran operasional dicatat');
            setShowModal(false);
            setForm({
                category: 'PERLENGKAPAN',
                description: '',
                amount: '',
                expenseDate: defRange.end,
                paymentMethod: 'CASH',
                notes: '',
            });
            fetchData();
        } catch (e: any) {
            toast.error(e.response?.data?.message || 'Gagal mencatat pengeluaran');
        }
    };

    const handleDelete = async (id: number) => {
        if (!confirm('Hapus catatan pengeluaran ini?')) return;
        try {
            await api.delete(`/expenses/${id}`);
            toast.success('Pengeluaran dihapus');
            fetchData();
        } catch (e: any) {
            toast.error(e.response?.data?.message || 'Gagal menghapus');
        }
    };

    const netProfit = Number(pnl?.netProfit || 0);
    const isProfit = netProfit >= 0;

    return (
        <VStack gap={4} width="100%">
            <PageHeader
                title="Laba Rugi (P&L) & Pengeluaran"
                subtitle="Hitung laba bersih (Net Profit) sesungguhnya setelah HPP dan biaya operasional toko (OpEx)"
                badge={<Badge variant={isProfit ? 'success' : 'error'} label={`Net Margin ${pnl?.netMarginPercent ?? 0}%`} />}
                actions={
                    <Button
                        variant="primary"
                        label="Catat Pengeluaran"
                        icon={<Plus size={16} />}
                        width={isMobile ? '100%' : undefined}
                        onClick={() => setShowModal(true)}
                    />
                }
            />

            <Card padding={3} elevation="none" style={{ width: '100%' }}>
                <Grid columns={isMobile ? 2 : 3} gap={2}>
                    <div style={{ display: 'flex', flexDirection: 'column', gap: 4, width: '100%' }}>
                        <label style={{ fontSize: 12.5, fontWeight: 600, color: '#52525b' }}>Dari Tanggal</label>
                        <input
                            type="date"
                            value={startDate}
                            onChange={(e) => setStartDate(e.target.value)}
                            style={{ height: 38, padding: '0 10px', borderRadius: 8, border: '1px solid #d4d4d8', fontSize: 13, width: '100%', boxSizing: 'border-box' }}
                        />
                    </div>
                    <div style={{ display: 'flex', flexDirection: 'column', gap: 4, width: '100%' }}>
                        <label style={{ fontSize: 12.5, fontWeight: 600, color: '#52525b' }}>Sampai Tanggal</label>
                        <input
                            type="date"
                            value={endDate}
                            onChange={(e) => setEndDate(e.target.value)}
                            style={{ height: 38, padding: '0 10px', borderRadius: 8, border: '1px solid #d4d4d8', fontSize: 13, width: '100%', boxSizing: 'border-box' }}
                        />
                    </div>
                    {!isMobile && (
                        <div style={{ display: 'flex', alignItems: 'flex-end' }}>
                            <Button variant="secondary" label="Terapkan Periode" onClick={fetchData} isLoading={loading} />
                        </div>
                    )}
                </Grid>
            </Card>

            <Grid columns={{ minWidth: 155, max: 4 }} gap={3}>
                <StatCard
                    title="Omzet Bersih"
                    value={`Rp ${Number(pnl?.netRevenue || 0).toLocaleString('id-ID')}`}
                    icon={<Wallet size={18} />}
                />
                <StatCard
                    title="Laba Kotor"
                    value={`Rp ${Number(pnl?.grossProfit || 0).toLocaleString('id-ID')}`}
                    icon={<Percent size={18} />}
                    badgeLabel={`Margin ${pnl?.grossMarginPercent ?? 0}%`}
                    badgeVariant="neutral"
                />
                <StatCard
                    title="Total OpEx"
                    value={`Rp ${Number(pnl?.totalExpenses || 0).toLocaleString('id-ID')}`}
                    icon={<Receipt size={18} />}
                />
                <StatCard
                    title="Laba Bersih (Net)"
                    value={`${netProfit < 0 ? '-' : ''}Rp ${Math.abs(netProfit).toLocaleString('id-ID')}`}
                    icon={isProfit ? <TrendingUp size={18} /> : <TrendingDown size={18} />}
                    badgeLabel={isProfit ? 'Untung' : 'Rugi'}
                    badgeVariant={isProfit ? 'success' : 'error'}
                />
            </Grid>

            {/* P&L Waterfall Statement */}
            <Card padding={4} elevation="none" style={{ width: '100%' }}>
                <VStack gap={2}>
                    <Heading level={5} weight="bold">Laporan Laba Rugi Ringkas</Heading>
                    <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 10, fontSize: 13.5 }}>
                        <span>Penjualan Kotor ({pnl?.transactions || 0} trx)</span>
                        <strong style={{ whiteSpace: 'nowrap', flexShrink: 0 }}>Rp {Number(pnl?.grossSales || 0).toLocaleString('id-ID')}</strong>
                    </div>
                    <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 10, fontSize: 13.5, color: '#be123c' }}>
                        <span>(-) Total Diskon & Promo</span>
                        <span style={{ whiteSpace: 'nowrap', flexShrink: 0 }}>-Rp {Number(pnl?.totalDiscounts || 0).toLocaleString('id-ID')}</span>
                    </div>
                    <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 10, fontSize: 13.5, color: '#be123c' }}>
                        <span>(-) HPP / Modal Terjual</span>
                        <span style={{ whiteSpace: 'nowrap', flexShrink: 0 }}>-Rp {Number(pnl?.cogs || 0).toLocaleString('id-ID')}</span>
                    </div>
                    <div style={{ borderTop: '1px dashed #d4d4d8', margin: '4px 0' }} />
                    <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 10, fontSize: 14, fontWeight: 700 }}>
                        <span>Laba Kotor (Gross Profit)</span>
                        <span style={{ whiteSpace: 'nowrap', flexShrink: 0 }}>Rp {Number(pnl?.grossProfit || 0).toLocaleString('id-ID')}</span>
                    </div>
                    <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 10, fontSize: 13.5, color: '#be123c' }}>
                        <span>(-) Pengeluaran OpEx</span>
                        <span style={{ whiteSpace: 'nowrap', flexShrink: 0 }}>-Rp {Number(pnl?.totalExpenses || 0).toLocaleString('id-ID')}</span>
                    </div>
                    <div style={{ borderTop: '2px solid #18181b', margin: '4px 0' }} />
                    <div
                        style={{
                            display: 'flex',
                            justifyContent: 'space-between',
                            alignItems: 'center',
                            gap: 10,
                            fontSize: isMobile ? 14.5 : 16,
                            fontWeight: 800,
                            color: isProfit ? '#047857' : '#be123c',
                        }}
                    >
                        <span>LABA BERSIH (NET)</span>
                        <span style={{ whiteSpace: 'nowrap', flexShrink: 0 }}>
                            {netProfit < 0 ? '-' : ''}Rp {Math.abs(netProfit).toLocaleString('id-ID')}
                        </span>
                    </div>
                </VStack>
            </Card>

            <Heading level={5} weight="bold">Rincian Pengeluaran Operasional</Heading>
            {expenses.length > 0 ? (
                <VStack gap={2} width="100%">
                    {expenses.map((ex) => (
                        <Card key={ex.id} padding={3} elevation="none" style={{ width: '100%' }}>
                            <HStack justify="between" align="center" gap={2}>
                                <VStack gap={0.5} style={{ minWidth: 0 }}>
                                    <HStack gap={2} align="center" wrap="wrap">
                                        <Text size="sm" weight="bold">{ex.description}</Text>
                                        <Badge variant="neutral" label={CATEGORY_LABELS[ex.category] || ex.category} />
                                    </HStack>
                                    <Text size="xsm" color="secondary">
                                        {ex.expenseDate} · {ex.paymentMethod}
                                        {ex.user?.name ? ` · oleh ${ex.user.name}` : ''}
                                    </Text>
                                </VStack>
                                <HStack gap={2} align="center">
                                    <Text size="sm" weight="bold" hasTabularNumbers style={{ color: '#be123c' }}>
                                        -Rp {Number(ex.amount).toLocaleString('id-ID')}
                                    </Text>
                                    <IconButton
                                        variant="ghost"
                                        size="sm"
                                        label="Hapus pengeluaran"
                                        icon={<Trash2 size={15} />}
                                        onClick={() => handleDelete(ex.id)}
                                    />
                                </HStack>
                            </HStack>
                        </Card>
                    ))}
                </VStack>
            ) : (
                <Card padding={4} elevation="none">
                    <EmptyState
                        title="Belum ada pengeluaran di periode ini"
                        description="Catat biaya listrik, plastik, gaji, atau operasional lainnya agar laporan Laba Bersih makin akurat."
                    />
                </Card>
            )}

            <Modal isOpen={showModal} onClose={() => setShowModal(false)} title="Catat Pengeluaran Operasional" width={480}>
                <form onSubmit={handleCreate}>
                    <VStack gap={3}>
                        <Selector
                            label="Kategori Biaya"
                            value={form.category}
                            onChange={(v) => setForm({ ...form, category: String(v) })}
                            options={Object.entries(CATEGORY_LABELS).map(([value, label]) => ({ value, label }))}
                            width="100%"
                        />
                        <TextInput
                            label="Deskripsi Pengeluaran"
                            value={form.description}
                            onChange={(v) => setForm({ ...form, description: v })}
                            placeholder="Contoh: Token Listrik PLN / Beli 2 Roll Kertas Thermal"
                            isRequired
                            width="100%"
                        />
                        <TextInput
                            label="Nominal (Rp)"
                            value={form.amount}
                            onChange={(v) => setForm({ ...form, amount: v.replace(/[^0-9]/g, '') })}
                            placeholder="150000"
                            isRequired
                            width="100%"
                        />
                        <Grid columns={2} gap={2}>
                            <div style={{ display: 'flex', flexDirection: 'column', gap: 4, width: '100%' }}>
                                <label style={{ fontSize: 13, fontWeight: 500, color: '#18181b' }}>Tanggal</label>
                                <input
                                    type="date"
                                    value={form.expenseDate}
                                    onChange={(e) => setForm({ ...form, expenseDate: e.target.value })}
                                    style={{ height: 38, padding: '0 10px', borderRadius: 8, border: '1px solid #d4d4d8', fontSize: 13, width: '100%', boxSizing: 'border-box' }}
                                />
                            </div>
                            <Selector
                                label="Sumber Dana"
                                value={form.paymentMethod}
                                onChange={(v) => setForm({ ...form, paymentMethod: String(v) })}
                                options={[
                                    { value: 'CASH', label: 'Kas Tunai' },
                                    { value: 'TRANSFER', label: 'Rekening / Transfer' },
                                    { value: 'EWALLET', label: 'E-Wallet' },
                                ]}
                                width="100%"
                            />
                        </Grid>
                        <HStack gap={2} justify="end" width="100%">
                            <Button type="button" variant="secondary" label="Batal" onClick={() => setShowModal(false)} width={isMobile ? '100%' : undefined} />
                            <Button type="submit" variant="primary" label="Simpan Pengeluaran" width={isMobile ? '100%' : undefined} />
                        </HStack>
                    </VStack>
                </form>
            </Modal>
        </VStack>
    );
};

export default Expenses;
