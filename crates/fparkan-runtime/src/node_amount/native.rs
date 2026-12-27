//! Control.dll RVA 0x10f30 on the borrowed owner and its live provider rows.

use fparkan_x87::X87Stack;

/// Words in the physical provider row captured at entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeAmountField {
    Amount,
    Accumulated,
    Ratio,
    Flags,
}

/// Owner words accessed by Control.dll 0x10f30.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeAmountOwnerField {
    Aggregate,
    Dirty,
    Selector,
    Flags,
    Class,
    Clock,
    ClockOffset,
    ScheduledClock,
    SuppressDepletion,
}

/// Each callback may change the owner or provider rows. A row token keeps the
/// address captured at entry, and subsequent reads must use that same row.
pub trait NodeAmountContext {
    type Error;
    type Row: Copy;

    fn bind_row(&mut self, ordinal: u32) -> Result<Self::Row, Self::Error>;
    fn read_row(&mut self, row: Self::Row, field: NodeAmountField) -> Result<u32, Self::Error>;
    fn write_row(
        &mut self,
        row: Self::Row,
        field: NodeAmountField,
        value: u32,
    ) -> Result<(), Self::Error>;
    fn read_owner(&mut self, field: NodeAmountOwnerField) -> Result<u32, Self::Error>;
    fn write_owner(&mut self, field: NodeAmountOwnerField, value: u32) -> Result<(), Self::Error>;
    /// Owner +0x04, slot +0x0c, selector 3.
    fn maximum(&mut self, ordinal: u32, stack: &mut X87Stack) -> Result<u32, Self::Error>;
    /// Owner +0x20, slot +0x34, selector 0x200.
    fn publish(
        &mut self,
        ordinal: u32,
        ratio: u32,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error>;
    fn schedule_present(&mut self) -> Result<bool, Self::Error>;
    /// Owner +0x34, slot +0x08, selector 0x15 and payload [7, 0].
    fn schedule(&mut self, stack: &mut X87Stack) -> Result<(), Self::Error>;
    /// Control.dll 0x11220, with effects enabled.
    fn update_stage(
        &mut self,
        ordinal: u32,
        stack: &mut X87Stack,
        errno: &mut u32,
    ) -> Result<(), Self::Error>;
}

// Control.dll RVA 0x10f30. Comparisons use the native FCOMP condition bits,
// including their unordered case. Stores retain the original binary32 cuts.
pub fn apply_node_delta_10f30<H: NodeAmountContext>(
    host: &mut H,
    ordinal: u32,
    delta: u32,
    accumulate: u32,
    stack: &mut X87Stack,
    errno: &mut u32,
) -> Result<(), H::Error> {
    use NodeAmountField as Row;
    use NodeAmountOwnerField as Owner;

    const ZERO: u32 = 0;
    stack.fld_m32(delta);
    if stack.fcomp_m32(ZERO) & 0x4000 != 0 {
        return Ok(());
    }

    let row = host.bind_row(ordinal)?;
    let previous = host.read_row(row, Row::Amount)?;
    stack.fld_m32(delta);
    stack.fadd_m32(previous);
    let sum = stack.fstp_m32();
    host.write_row(row, Row::Amount, sum)?;
    let maximum = host.maximum(ordinal, stack)?;

    stack.fld_m32(ZERO);
    let amount = host.read_row(row, Row::Amount)?;
    let candidate = if stack.fcomp_m32(amount) & 0x4100 != 0 {
        amount
    } else {
        ZERO
    };
    stack.fld_m32(maximum);
    let amount = if stack.fcomp_m32(candidate) & 0x0100 != 0 {
        maximum
    } else {
        candidate
    };
    stack.fld_m32(previous);
    let same = stack.fcomp_m32(amount) & 0x4000 != 0;
    host.write_row(row, Row::Amount, amount)?;
    if same {
        return Ok(());
    }

    if accumulate as u8 != 0 {
        stack.fld_m32(amount);
        stack.fsub_m32(previous);
        let accumulated = host.read_row(row, Row::Accumulated)?;
        stack.fadd_m32(accumulated);
        let accumulated = stack.fstp_m32();
        host.write_row(row, Row::Accumulated, accumulated)?;
        if host.read_owner(Owner::SuppressDepletion)? as u8 != 0 {
            host.write_row(row, Row::Amount, previous)?;
            return Ok(());
        }
    }

    stack.fld_m32(amount);
    stack.fsub_m32(previous);
    stack.fadd_m32(host.read_owner(Owner::Aggregate)?);
    let aggregate = stack.fstp_m32();
    stack.fld_m32(ZERO);
    let aggregate = if stack.fcomp_m32(aggregate) & 0x4100 != 0 {
        aggregate
    } else {
        ZERO
    };
    host.write_owner(Owner::Dirty, 1)?;
    host.write_owner(Owner::Aggregate, aggregate)?;

    stack.fld_m32(amount);
    stack.fdiv_m32(maximum);
    let ratio = stack.fst_m32();
    let stored_ratio = stack.fstp_m32();
    host.write_row(row, Row::Ratio, stored_ratio)?;
    host.publish(ordinal, ratio, stack)?;

    let amount = host.read_row(row, Row::Amount)?;
    stack.fld_m32(amount);
    if stack.fcomp_m32(ZERO) & 0x4000 == 0 {
        let flags = host.read_row(row, Row::Flags)?;
        host.write_row(row, Row::Flags, flags & !0x10)?;
        return Ok(());
    }
    let flags = host.read_row(row, Row::Flags)?;
    host.write_row(row, Row::Flags, flags | 0x10)?;
    if ordinal != 0 && flags & 1 == 0 {
        return Ok(());
    }
    if host.read_owner(Owner::Selector)? == 0xfffe {
        return Ok(());
    }
    host.write_owner(Owner::Selector, 0xfffe)?;
    if host.read_owner(Owner::Flags)? & 0x1000_0000 != 0 || host.read_owner(Owner::Class)? == 3 {
        return Ok(());
    }
    stack.fild_m64(i64::from(host.read_owner(Owner::Clock)?));
    stack.fadd_m32(host.read_owner(Owner::ClockOffset)?);
    let scheduled = stack.fstp_m32();
    host.write_owner(Owner::ScheduledClock, scheduled)?;
    if host.schedule_present()? {
        host.schedule(stack)?;
    }
    stack.fld_m32(host.read_owner(Owner::Aggregate)?);
    stack.fchs();
    let delta = stack.fstp_m32();
    apply_node_delta_10f30(host, 0, delta, accumulate, stack, errno)?;
    host.update_stage(0, stack, errno)
}
